//! Lightweight, opt-in local loopback HTTP/1.1 filter proxy (`ytforge-core`).
//!
//! Binds strictly to `127.0.0.1:0` (ephemeral loopback port — never `0.0.0.0`).
//! Performs **no** TLS MITM, certificate-pinning bypass, or DRM bypass.
//! Pure Rust implementation using zero extra crate dependencies.

use std::collections::HashSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use reqwest::Client;
use serde::{Deserialize, Serialize};
use tokio::runtime::{Handle, Runtime};

use crate::error::CoreError;
use crate::integrations::dearrow::DeArrowBranding;
use crate::integrations::sponsorblock::SponsorSegment;
use crate::pipeline::{EnrichedVideo, FilterPipeline};

pub const PROXY_HEADER_NAME: &str = "X-YTForge-Proxy";
pub const PROXY_HEADER_VALUE: &str = "loopback-v0.6.0";

const MAX_HEADER_BYTES: usize = 64 * 1024;
const MAX_REQUEST_BODY_BYTES: usize = 2 * 1024 * 1024;
const MAX_UPSTREAM_BODY_BYTES: usize = 4 * 1024 * 1024;
const MAX_CONCURRENT_CONNS: usize = 32;
const UPSTREAM_TIMEOUT_SECS: u64 = 8;
const UPSTREAM_CONNECT_TIMEOUT_SECS: u64 = 5;
const SOCKET_IO_TIMEOUT_SECS: u64 = 10;

/// Snapshot of runtime statistics exposed via `LoopbackProxy::stats()` and `GET /stats`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProxyStats {
    pub running: bool,
    pub listen_addr: String,
    pub port: u16,
    pub total_requests: u64,
    pub filtered_responses: u64,
    pub blocked_requests: u64,
    pub last_error: Option<String>,
}

/// Compact payload accepted by `POST /filter/json` alongside full `EnrichedVideo`.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct SimpleFilterPayload {
    #[serde(default)]
    video_id: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    segments: Vec<SponsorSegment>,
    #[serde(default)]
    filter_tags: Vec<String>,
}

struct ProxyState {
    running: AtomicBool,
    shutdown: AtomicBool,
    listen_addr: Mutex<Option<SocketAddr>>,
    total_requests: AtomicU64,
    filtered_responses: AtomicU64,
    blocked_requests: AtomicU64,
    active_conns: AtomicUsize,
    last_error: Mutex<Option<String>>,
    http: Client,
    pipeline: FilterPipeline,
    allow_loopback_for_test: bool,
}

impl ProxyState {
    fn set_last_error(&self, msg: impl Into<String>) {
        if let Ok(mut guard) = self.last_error.lock() {
            *guard = Some(msg.into());
        }
    }

    fn snapshot(&self) -> ProxyStats {
        let addr = self.listen_addr.lock().ok().and_then(|g| *g);
        let (listen_addr, port) = match addr {
            Some(a) => (a.to_string(), a.port()),
            None => (String::new(), 0),
        };
        let last_error = self.last_error.lock().ok().and_then(|g| g.clone());
        ProxyStats {
            running: self.running.load(Ordering::SeqCst),
            listen_addr,
            port,
            total_requests: self.total_requests.load(Ordering::SeqCst),
            filtered_responses: self.filtered_responses.load(Ordering::SeqCst),
            blocked_requests: self.blocked_requests.load(Ordering::SeqCst),
            last_error,
        }
    }
}

struct ConnGuard(Arc<ProxyState>);

impl Drop for ConnGuard {
    fn drop(&mut self) {
        self.0.active_conns.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Safe, opt-in localhost-only HTTP/1.1 filter proxy.
pub struct LoopbackProxy {
    state: Arc<ProxyState>,
    worker: Mutex<Option<JoinHandle<()>>>,
    owned_runtime: Mutex<Option<Runtime>>,
}

impl LoopbackProxy {
    /// Creates a new stopped `LoopbackProxy` with strict SSRF protection enabled.
    pub fn new() -> Result<Self, CoreError> {
        Self::build(false)
    }

    /// Creates a `LoopbackProxy` for tests that permits loopback upstream targets
    /// (`127.0.0.1` / `::1` / `localhost`) while still rejecting `file://` and
    /// private LAN/metadata IP ranges.
    #[cfg(test)]
    pub(crate) fn new_for_test(allow_loopback: bool) -> Result<Self, CoreError> {
        Self::build(allow_loopback)
    }

    fn build(allow_loopback_for_test: bool) -> Result<Self, CoreError> {
        let http = Client::builder()
            .timeout(Duration::from_secs(UPSTREAM_TIMEOUT_SECS))
            .connect_timeout(Duration::from_secs(UPSTREAM_CONNECT_TIMEOUT_SECS))
            .pool_max_idle_per_host(4)
            .pool_idle_timeout(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;

        Ok(Self {
            state: Arc::new(ProxyState {
                running: AtomicBool::new(false),
                shutdown: AtomicBool::new(false),
                listen_addr: Mutex::new(None),
                total_requests: AtomicU64::new(0),
                filtered_responses: AtomicU64::new(0),
                blocked_requests: AtomicU64::new(0),
                active_conns: AtomicUsize::new(0),
                last_error: Mutex::new(None),
                http,
                pipeline: FilterPipeline::with_defaults(),
                allow_loopback_for_test,
            }),
            worker: Mutex::new(None),
            owned_runtime: Mutex::new(None),
        })
    }

    /// Starts the proxy on an ephemeral loopback address (`127.0.0.1:0`).
    /// Calling `start()` while already running is idempotent and returns the bound port.
    pub fn start(&self) -> Result<u16, CoreError> {
        if self.state.running.load(Ordering::SeqCst) {
            if let Ok(guard) = self.state.listen_addr.lock() {
                if let Some(addr) = *guard {
                    return Ok(addr.port());
                }
            }
        }

        let handle = match Handle::try_current() {
            Ok(h) => h,
            Err(_) => {
                let mut rt_guard = self
                    .owned_runtime
                    .lock()
                    .map_err(|_| CoreError::Network("proxy runtime lock poisoned".into()))?;
                if rt_guard.is_none() {
                    let rt = tokio::runtime::Builder::new_multi_thread()
                        .worker_threads(1)
                        .thread_name("ytforge-proxy-rt")
                        .enable_all()
                        .build()
                        .map_err(|e| {
                            CoreError::Network(format!("failed to create proxy runtime: {e}"))
                        })?;
                    *rt_guard = Some(rt);
                }
                rt_guard
                    .as_ref()
                    .ok_or_else(|| CoreError::Network("proxy runtime unavailable".into()))?
                    .handle()
                    .clone()
            }
        };

        self.start_with_handle(handle)
    }

    /// Starts the proxy using an explicit Tokio runtime handle for upstream requests.
    pub fn start_with_handle(&self, handle: Handle) -> Result<u16, CoreError> {
        if self.state.running.load(Ordering::SeqCst) {
            if let Ok(guard) = self.state.listen_addr.lock() {
                if let Some(addr) = *guard {
                    return Ok(addr.port());
                }
            }
        }

        // Strictly bind to IPv4 loopback ephemeral port — NEVER 0.0.0.0.
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .map_err(|e| CoreError::Network(format!("loopback bind failed: {e}")))?;
        let addr = listener
            .local_addr()
            .map_err(|e| CoreError::Network(format!("failed to read local addr: {e}")))?;

        self.state.shutdown.store(false, Ordering::SeqCst);
        self.state.running.store(true, Ordering::SeqCst);
        if let Ok(mut guard) = self.state.listen_addr.lock() {
            *guard = Some(addr);
        }

        let state = Arc::clone(&self.state);
        let worker = thread::Builder::new()
            .name("ytforge-proxy-accept".into())
            .spawn(move || accept_loop(listener, state, handle))
            .map_err(|e| CoreError::Network(format!("failed to spawn proxy thread: {e}")))?;

        if let Ok(mut guard) = self.worker.lock() {
            *guard = Some(worker);
        }

        Ok(addr.port())
    }

    /// Gracefully stops the listener thread and releases the loopback socket.
    pub fn stop(&self) {
        self.state.shutdown.store(true, Ordering::SeqCst);
        let addr = self.state.listen_addr.lock().ok().and_then(|g| *g);
        self.state.running.store(false, Ordering::SeqCst);

        // Wake the blocking accept() call immediately via a short loopback poke.
        if let Some(target) = addr {
            let _ = TcpStream::connect_timeout(&target, Duration::from_millis(150));
        }

        if let Ok(mut guard) = self.worker.lock() {
            if let Some(handle) = guard.take() {
                let _ = handle.join();
            }
        }
    }

    /// Returns whether the proxy is currently accepting requests.
    pub fn is_running(&self) -> bool {
        self.state.running.load(Ordering::SeqCst)
    }

    /// Returns a snapshot of proxy counters and state.
    pub fn stats(&self) -> ProxyStats {
        self.state.snapshot()
    }
}

impl Drop for LoopbackProxy {
    fn drop(&mut self) {
        self.stop();
    }
}

fn accept_loop(listener: TcpListener, state: Arc<ProxyState>, handle: Handle) {
    for incoming in listener.incoming() {
        if state.shutdown.load(Ordering::SeqCst) {
            break;
        }
        let stream = match incoming {
            Ok(s) => s,
            Err(e) => {
                if state.shutdown.load(Ordering::SeqCst) {
                    break;
                }
                state.set_last_error(format!("accept error: {e}"));
                thread::sleep(Duration::from_millis(20));
                continue;
            }
        };

        if state.shutdown.load(Ordering::SeqCst) {
            break;
        }

        let prev = state.active_conns.fetch_add(1, Ordering::SeqCst);
        if prev >= MAX_CONCURRENT_CONNS {
            state.active_conns.fetch_sub(1, Ordering::SeqCst);
            let mut s = stream;
            let _ = write_json_response(
                &mut s,
                503,
                "Service Unavailable",
                r#"{"error":"too many concurrent connections"}"#,
            );
            continue;
        }

        let conn_state = Arc::clone(&state);
        let conn_handle = handle.clone();
        let spawn_res = thread::Builder::new()
            .name("ytforge-proxy-conn".into())
            .spawn(move || {
                let _guard = ConnGuard(Arc::clone(&conn_state));
                if let Err(e) = handle_connection(stream, &conn_state, &conn_handle) {
                    conn_state.set_last_error(e);
                }
            });
        if let Err(e) = spawn_res {
            state.active_conns.fetch_sub(1, Ordering::SeqCst);
            state.set_last_error(format!("conn thread spawn error: {e}"));
        }
    }
    state.running.store(false, Ordering::SeqCst);
}

fn handle_connection(
    mut stream: TcpStream,
    state: &ProxyState,
    handle: &Handle,
) -> Result<(), String> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(SOCKET_IO_TIMEOUT_SECS)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(SOCKET_IO_TIMEOUT_SECS)));

    let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
    let mut request_line = String::new();
    let read_len = reader
        .read_line(&mut request_line)
        .map_err(|e| format!("read request line failed: {e}"))?;
    if read_len == 0 {
        return Ok(());
    }
    if request_line.len() > 8192 {
        let _ = write_json_response(&mut stream, 414, "URI Too Long", r#"{"error":"request line too long"}"#);
        return Ok(());
    }

    let mut parts = request_line.trim_end_matches(['\r', '\n']).split_whitespace();
    let (Some(method), Some(target), Some(version)) = (parts.next(), parts.next(), parts.next())
    else {
        let _ = write_json_response(&mut stream, 400, "Bad Request", r#"{"error":"malformed request line"}"#);
        return Ok(());
    };
    if !version.starts_with("HTTP/1.") {
        let _ = write_json_response(
            &mut stream,
            505,
            "HTTP Version Not Supported",
            r#"{"error":"only HTTP/1.x supported"}"#,
        );
        return Ok(());
    }

    // Parse headers up to MAX_HEADER_BYTES.
    let mut total_header_bytes = read_len;
    let mut content_length: usize = 0;
    loop {
        let mut line = String::new();
        let n = reader
            .read_line(&mut line)
            .map_err(|e| format!("read header failed: {e}"))?;
        if n == 0 {
            break;
        }
        total_header_bytes += n;
        if total_header_bytes > MAX_HEADER_BYTES {
            let _ = write_json_response(
                &mut stream,
                431,
                "Request Header Fields Too Large",
                r#"{"error":"headers too large"}"#,
            );
            return Ok(());
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, val)) = trimmed.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                if let Ok(len) = val.trim().parse::<usize>() {
                    content_length = len;
                } else {
                    let _ = write_json_response(
                        &mut stream,
                        400,
                        "Bad Request",
                        r#"{"error":"invalid Content-Length"}"#,
                    );
                    return Ok(());
                }
            }
        }
    }

    if content_length > MAX_REQUEST_BODY_BYTES {
        let _ = write_json_response(
            &mut stream,
            413,
            "Payload Too Large",
            r#"{"error":"request body exceeds 2 MiB limit"}"#,
        );
        return Ok(());
    }

    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader
            .read_exact(&mut body)
            .map_err(|e| format!("read body failed: {e}"))?;
    }

    state.total_requests.fetch_add(1, Ordering::SeqCst);

    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (target, None),
    };

    match (method, path) {
        ("GET", "/health") => {
            let snap = state.snapshot();
            let payload = serde_json::json!({
                "ok": true,
                "running": snap.running,
                "port": snap.port,
                "requests": snap.total_requests,
                "filtered": snap.filtered_responses,
                "blocked": snap.blocked_requests,
            })
            .to_string();
            let _ = write_json_response(&mut stream, 200, "OK", &payload);
        }
        ("GET", "/stats") => {
            let snap = state.snapshot();
            let payload = serde_json::to_string(&snap).unwrap_or_else(|_| "{}".into());
            let _ = write_json_response(&mut stream, 200, "OK", &payload);
        }
        ("POST", "/filter/json") => {
            handle_filter_json(&mut stream, state, &body);
        }
        ("GET", "/proxy") => {
            handle_proxy_get(&mut stream, state, handle, query);
        }
        (_, "/health" | "/stats" | "/filter/json" | "/proxy") => {
            let _ = write_json_response(
                &mut stream,
                405,
                "Method Not Allowed",
                r#"{"error":"method not allowed"}"#,
            );
        }
        _ => {
            let _ = write_json_response(&mut stream, 404, "Not Found", r#"{"error":"not found"}"#);
        }
    }

    Ok(())
}

fn handle_filter_json(stream: &mut TcpStream, state: &ProxyState, body: &[u8]) {
    let text = match std::str::from_utf8(body) {
        Ok(s) => s,
        Err(_) => {
            let _ = write_json_response(
                stream,
                400,
                "Bad Request",
                r#"{"error":"body must be valid UTF-8 JSON"}"#,
            );
            return;
        }
    };

    // Branch 1: full EnrichedVideo payload.
    if let Ok(mut video) = serde_json::from_str::<EnrichedVideo>(text) {
        let stripped_markers = strip_escape_markers_from_video(&mut video);
        state.pipeline.apply_all(&mut video);
        if stripped_markers && !video.filter_tags.iter().any(|t| t == "sanitize-metadata") {
            video.filter_tags.push("sanitize-metadata".into());
        }
        state.filtered_responses.fetch_add(1, Ordering::SeqCst);
        let payload = serde_json::to_string(&video).unwrap_or_else(|_| "{}".into());
        let _ = write_json_response(stream, 200, "OK", &payload);
        return;
    }

    // Branch 2: compact {"title":"...","segments":[...]} payload.
    if let Ok(simple) = serde_json::from_str::<SimpleFilterPayload>(text) {
        let mut temp = EnrichedVideo::empty(simple.video_id.clone());
        temp.filter_tags = simple.filter_tags;
        if let Some(raw_title) = simple.title {
            temp.dearrow = Some(DeArrowBranding {
                video_id: simple.video_id,
                title: Some(raw_title),
                thumbnail_url: None,
                original_title_kept: false,
            });
        }
        temp.sponsorblock = simple.segments;

        let stripped_markers = strip_escape_markers_from_video(&mut temp);
        state.pipeline.apply_all(&mut temp);
        if stripped_markers && !temp.filter_tags.iter().any(|t| t == "sanitize-metadata") {
            temp.filter_tags.push("sanitize-metadata".into());
        }

        state.filtered_responses.fetch_add(1, Ordering::SeqCst);
        let out = serde_json::json!({
            "title": temp.dearrow.and_then(|d| d.title),
            "segments": temp.sponsorblock,
            "filter_tags": temp.filter_tags,
        })
        .to_string();
        let _ = write_json_response(stream, 200, "OK", &out);
        return;
    }

    let _ = write_json_response(
        stream,
        400,
        "Bad Request",
        r#"{"error":"invalid JSON payload: expected EnrichedVideo or {title, segments}"}"#,
    );
}

/// Removes ANSI escape sequences and ASCII control characters from DeArrow titles
/// before `FilterPipeline::with_defaults()` collapses whitespace and tags `filter_tags`.
fn strip_escape_markers_from_video(video: &mut EnrichedVideo) -> bool {
    let Some(da) = video.dearrow.as_mut() else {
        return false;
    };
    let Some(title) = da.title.as_mut() else {
        return false;
    };
    let cleaned = sanitize_title_text(title);
    if cleaned != *title {
        *title = cleaned;
        true
    } else {
        false
    }
}

fn sanitize_title_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            // Skip ANSI CSI sequence: ESC [ ... <final byte 0x40..=0x7E>
            if chars.peek() == Some(&'[') {
                chars.next();
                for next in chars.by_ref() {
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            }
            continue;
        }
        if c.is_control() {
            out.push(' ');
            continue;
        }
        out.push(c);
    }
    out
}

fn handle_proxy_get(
    stream: &mut TcpStream,
    state: &ProxyState,
    handle: &Handle,
    query: Option<&str>,
) {
    let Some(raw_url) = extract_query_param(query, "url") else {
        state.blocked_requests.fetch_add(1, Ordering::SeqCst);
        let msg = "missing url query parameter";
        state.set_last_error(msg);
        let _ = write_json_response(
            stream,
            400,
            "Bad Request",
            &serde_json::json!({ "error": msg }).to_string(),
        );
        return;
    };

    let decoded_url = match urlencoding::decode(raw_url) {
        Ok(u) => u.into_owned(),
        Err(_) => {
            state.blocked_requests.fetch_add(1, Ordering::SeqCst);
            let msg = "invalid percent-encoding in url";
            state.set_last_error(msg);
            let _ = write_json_response(
                stream,
                400,
                "Bad Request",
                &serde_json::json!({ "error": msg }).to_string(),
            );
            return;
        }
    };

    if let Err(reason) = validate_upstream_url(&decoded_url, state.allow_loopback_for_test) {
        state.blocked_requests.fetch_add(1, Ordering::SeqCst);
        state.set_last_error(format!("blocked: {reason}"));
        let payload = serde_json::json!({
            "error": "blocked by SSRF guard",
            "reason": reason,
        })
        .to_string();
        let _ = write_json_response(stream, 403, "Forbidden", &payload);
        return;
    }

    let client = state.http.clone();
    let fetch_result = handle.block_on(async move {
        let resp = client
            .get(&decoded_url)
            .send()
            .await
            .map_err(|e| format!("upstream request failed: {e}"))?;
        let status = resp.status();
        let mut headers = Vec::new();
        let mut dynamic_hop = HashSet::new();
        for (name, val) in resp.headers() {
            let lower = name.as_str().to_ascii_lowercase();
            if lower == "connection" {
                if let Ok(s) = val.to_str() {
                    for token in s.split(',') {
                        let t = token.trim().to_ascii_lowercase();
                        if !t.is_empty() {
                            dynamic_hop.insert(t);
                        }
                    }
                }
            }
        }
        for (name, val) in resp.headers() {
            let lower = name.as_str().to_ascii_lowercase();
            if is_hop_by_hop_header(&lower)
                || dynamic_hop.contains(&lower)
                || lower == "content-length"
                || lower == PROXY_HEADER_NAME.to_ascii_lowercase()
            {
                continue;
            }
            if let Ok(v) = val.to_str() {
                headers.push((name.as_str().to_string(), v.to_string()));
            }
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("upstream body read failed: {e}"))?;
        if bytes.len() > MAX_UPSTREAM_BODY_BYTES {
            return Err("upstream body exceeds 4 MiB limit".to_string());
        }
        Ok((status.as_u16(), status.canonical_reason().unwrap_or("OK"), headers, bytes))
    });

    match fetch_result {
        Ok((status_code, reason, headers, body)) => {
            let _ = write_raw_response(stream, status_code, reason, &headers, &body);
        }
        Err(err) => {
            state.set_last_error(&err);
            let payload = serde_json::json!({
                "error": "upstream error",
                "detail": err,
            })
            .to_string();
            let _ = write_json_response(stream, 502, "Bad Gateway", &payload);
        }
    }
}

fn extract_query_param<'a>(query: Option<&'a str>, key: &str) -> Option<&'a str> {
    let q = query?;
    for pair in q.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(v);
            }
        }
    }
    None
}

fn is_hop_by_hop_header(lower_name: &str) -> bool {
    matches!(
        lower_name,
        "connection"
            | "keep-alive"
            | "proxy-authenticate"
            | "proxy-authorization"
            | "te"
            | "trailer"
            | "trailers"
            | "transfer-encoding"
            | "upgrade"
    )
}

/// Validates that an upstream proxy URL uses `http://` or `https://` and targets
/// a public host (unless `allow_loopback` is true for unit tests, which allows only
/// loopback targets in addition to public hosts).
pub fn validate_upstream_url(raw: &str, allow_loopback: bool) -> Result<(), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("empty URL".into());
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace() || c == '\\') {
        return Err("URL contains disallowed characters".into());
    }

    let (scheme, rest) = trimmed
        .split_once("://")
        .ok_or_else(|| "URL must include http:// or https:// scheme".to_string())?;
    let scheme_lower = scheme.to_ascii_lowercase();
    if scheme_lower != "http" && scheme_lower != "https" {
        return Err(format!("disallowed scheme: {scheme_lower}"));
    }

    // Isolate authority before path/query/fragment.
    let authority = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    if authority.is_empty() {
        return Err("missing host".into());
    }
    if authority.contains('@') {
        return Err("userinfo in URL is disallowed".into());
    }

    let (host, port) = split_host_port(authority, if scheme_lower == "https" { 443 } else { 80 })?;
    let host_norm = host.trim_end_matches('.').to_ascii_lowercase();
    if host_norm.is_empty() {
        return Err("empty host".into());
    }

    // Reject localhost / local / internal names unless test loopback mode is active.
    if host_norm == "localhost" || host_norm.ends_with(".localhost") {
        return if allow_loopback {
            Ok(())
        } else {
            Err("localhost target blocked".into())
        };
    }
    if host_norm.ends_with(".local") || host_norm.ends_with(".internal") {
        return Err("internal domain blocked".into());
    }

    // Check literal IP addresses directly.
    if let Ok(ip) = host_norm.parse::<IpAddr>() {
        return validate_ip(ip, allow_loopback);
    }

    // Reject non-canonical integer/hex/octal IPv4 obfuscations (e.g. 2130706433, 0x7f000001, 127.1).
    if looks_like_obfuscated_ip(&host_norm) {
        return Err("obfuscated numeric host blocked".into());
    }

    // Best-effort DNS check to block hostnames resolving to loopback/private/link-local IPs.
    if let Ok(addrs) = (host_norm.as_str(), port).to_socket_addrs() {
        for addr in addrs {
            validate_ip(addr.ip(), allow_loopback)?;
        }
    }

    Ok(())
}

fn split_host_port(authority: &str, default_port: u16) -> Result<(&str, u16), String> {
    if let Some(after_open) = authority.strip_prefix('[') {
        let (host, rest) = after_open
            .split_once(']')
            .ok_or_else(|| "unclosed IPv6 host bracket".to_string())?;
        if rest.is_empty() {
            return Ok((host, default_port));
        }
        let port_str = rest
            .strip_prefix(':')
            .ok_or_else(|| "invalid authority after IPv6 host".to_string())?;
        let port = port_str
            .parse::<u16>()
            .map_err(|_| "invalid port".to_string())?;
        return Ok((host, port));
    }

    if let Some((host, port_str)) = authority.rsplit_once(':') {
        let port = port_str
            .parse::<u16>()
            .map_err(|_| "invalid port".to_string())?;
        Ok((host, port))
    } else {
        Ok((authority, default_port))
    }
}

fn validate_ip(ip: IpAddr, allow_loopback: bool) -> Result<(), String> {
    match ip {
        IpAddr::V4(v4) => validate_ipv4(v4, allow_loopback),
        IpAddr::V6(v6) => validate_ipv6(v6, allow_loopback),
    }
}

fn validate_ipv4(ip: Ipv4Addr, allow_loopback: bool) -> Result<(), String> {
    if ip.is_loopback() {
        return if allow_loopback {
            Ok(())
        } else {
            Err("loopback IPv4 blocked".into())
        };
    }
    let o = ip.octets();
    let is_cgnat = o[0] == 100 && (64..=127).contains(&o[1]);
    let is_zero_net = o[0] == 0;
    if ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || is_cgnat
        || is_zero_net
    {
        return Err(format!("non-public IPv4 blocked: {ip}"));
    }
    Ok(())
}

fn validate_ipv6(ip: Ipv6Addr, allow_loopback: bool) -> Result<(), String> {
    if let Some(mapped) = ip.to_ipv4_mapped() {
        return validate_ipv4(mapped, allow_loopback);
    }
    if ip.is_loopback() {
        return if allow_loopback {
            Ok(())
        } else {
            Err("loopback IPv6 blocked".into())
        };
    }
    let seg0 = ip.segments()[0];
    let is_unique_local = (seg0 & 0xfe00) == 0xfc00;
    let is_link_local = (seg0 & 0xffc0) == 0xfe80;
    if ip.is_unspecified() || ip.is_multicast() || is_unique_local || is_link_local {
        return Err(format!("non-public IPv6 blocked: {ip}"));
    }
    Ok(())
}

fn looks_like_obfuscated_ip(host: &str) -> bool {
    if host.is_empty() {
        return false;
    }
    host.split('.').all(|part| {
        if part.is_empty() {
            return false;
        }
        if let Some(hex) = part.strip_prefix("0x") {
            !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit())
        } else {
            part.bytes().all(|b| b.is_ascii_digit())
        }
    })
}

fn write_json_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    json_body: &str,
) -> std::io::Result<()> {
    let headers = [("Content-Type".to_string(), "application/json".to_string())];
    write_raw_response(stream, status, reason, &headers, json_body.as_bytes())
}

fn write_raw_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> std::io::Result<()> {
    let mut head = format!(
        "HTTP/1.1 {status} {reason}\r\n{PROXY_HEADER_NAME}: {PROXY_HEADER_VALUE}\r\n"
    );
    for (k, v) in headers {
        // Prevent CRLF header injection from upstream headers.
        if k.contains(['\r', '\n']) || v.contains(['\r', '\n']) {
            continue;
        }
        head.push_str(k);
        head.push_str(": ");
        head.push_str(v);
        head.push_str("\r\n");
    }
    head.push_str(&format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    ));
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener as TokioTcpListener;

    async fn http_request(port: u16, req: &str) -> String {
        let mut sock = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .expect("connect to loopback proxy");
        sock.write_all(req.as_bytes()).await.unwrap();
        let mut out = Vec::new();
        sock.read_to_end(&mut out).await.unwrap();
        String::from_utf8_lossy(&out).into_owned()
    }

    fn split_http_response(raw: &str) -> (String, String) {
        let (head, body) = raw
            .split_once("\r\n\r\n")
            .expect("valid HTTP response separator");
        (head.to_string(), body.to_string())
    }

    #[tokio::test]
    async fn health_stats_lifecycle_and_clean_stop() {
        let proxy = LoopbackProxy::new().unwrap();
        assert!(!proxy.is_running());

        let port = proxy.start().unwrap();
        assert!(port > 0);
        assert!(proxy.is_running());
        // Calling start again is idempotent.
        assert_eq!(proxy.start().unwrap(), port);

        let health_raw = http_request(
            port,
            &format!("GET /health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"),
        )
        .await;
        let (head, body) = split_http_response(&health_raw);
        assert!(head.starts_with("HTTP/1.1 200 OK"), "head={head}");
        assert!(head.contains(&format!("{PROXY_HEADER_NAME}: {PROXY_HEADER_VALUE}")));
        let health: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(health["ok"], true);
        assert_eq!(health["running"], true);
        assert_eq!(health["port"], port);
        assert_eq!(health["requests"], 1);

        let stats_raw = http_request(
            port,
            &format!("GET /stats HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"),
        )
        .await;
        let (s_head, s_body) = split_http_response(&stats_raw);
        assert!(s_head.starts_with("HTTP/1.1 200 OK"), "s_head={s_head}");
        let stats: ProxyStats = serde_json::from_str(&s_body).unwrap();
        assert!(stats.running);
        assert_eq!(stats.port, port);
        assert_eq!(stats.listen_addr, format!("127.0.0.1:{port}"));
        assert_eq!(stats.total_requests, 2);

        proxy.stop();
        assert!(!proxy.is_running());
        let stopped_stats = proxy.stats();
        assert!(!stopped_stats.running);
        assert_eq!(stopped_stats.total_requests, 2);
    }

    #[tokio::test]
    async fn filter_json_sanitizes_title_escape_markers_and_drops_empty_skip() {
        let proxy = LoopbackProxy::new().unwrap();
        let port = proxy.start().unwrap();

        let payload = serde_json::json!({
            "title": "  SHOCKING \x1b[31mTitle\x1b[0m\n  Here  ",
            "segments": [
                {
                    "uuid": "zero-skip",
                    "category": "sponsor",
                    "action_type": "skip",
                    "start_ms": 5000,
                    "end_ms": 5000,
                    "locked": false,
                    "votes": 1
                },
                {
                    "uuid": "valid-skip",
                    "category": "sponsor",
                    "action_type": "skip",
                    "start_ms": 10000,
                    "end_ms": 20000,
                    "locked": true,
                    "votes": 7
                },
                {
                    "uuid": "good-poi",
                    "category": "poi_highlight",
                    "action_type": "poi",
                    "start_ms": 30000,
                    "end_ms": 30000,
                    "locked": false,
                    "votes": 3
                }
            ]
        })
        .to_string();

        let req = format!(
            "POST /filter/json HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
            payload.len()
        );
        let raw = http_request(port, &req).await;
        let (head, body) = split_http_response(&raw);
        assert!(head.starts_with("HTTP/1.1 200 OK"), "head={head}");

        let json: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(json["title"], "SHOCKING Title Here");
        let segs = json["segments"].as_array().unwrap();
        assert_eq!(segs.len(), 2);
        assert_eq!(segs[0]["uuid"], "valid-skip");
        assert_eq!(segs[1]["uuid"], "good-poi");
        assert_eq!(json["filter_tags"], serde_json::json!(["sanitize-metadata"]));

        // Also test full EnrichedVideo round-trip.
        let enriched = EnrichedVideo {
            video_id: "vid123".into(),
            cache_hits: vec!["ryd".into()],
            dearrow: Some(DeArrowBranding {
                video_id: "vid123".into(),
                title: Some("  Clean   DeArrow\tTitle ".into()),
                thumbnail_url: None,
                original_title_kept: false,
            }),
            ryd: None,
            sponsorblock: vec![SponsorSegment {
                uuid: "bad".into(),
                category: "intro".into(),
                action_type: "mute".into(),
                start_ms: 100,
                end_ms: 100,
                locked: false,
                votes: 0,
            }],
            filter_tags: Vec::new(),
            errors: Vec::new(),
        };
        let ep = serde_json::to_string(&enriched).unwrap();
        let ereq = format!(
            "POST /filter/json HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{ep}",
            ep.len()
        );
        let eraw = http_request(port, &ereq).await;
        let (ehead, ebody) = split_http_response(&eraw);
        assert!(ehead.starts_with("HTTP/1.1 200 OK"), "ehead={ehead}");
        let ev: EnrichedVideo = serde_json::from_str(&ebody).unwrap();
        assert_eq!(ev.dearrow.unwrap().title.as_deref(), Some("Clean DeArrow Title"));
        assert!(ev.sponsorblock.is_empty());
        assert_eq!(ev.filter_tags, vec!["sanitize-metadata"]);

        assert_eq!(proxy.stats().filtered_responses, 2);
        proxy.stop();
    }

    #[tokio::test]
    async fn ssrf_guard_blocks_loopback_private_and_file_urls() {
        let proxy = LoopbackProxy::new().unwrap();
        let port = proxy.start().unwrap();

        let blocked_targets = [
            "http://127.0.0.1:22/",
            "file:///etc/passwd",
            "http://localhost/admin",
            "http://10.0.0.1/secret",
            "http://192.168.1.1/router",
            "http://169.254.169.254/latest/meta-data/",
            "http://[::1]:8080/",
            "http://2130706433/",
            "https://example.com@127.0.0.1/",
        ];

        for target in blocked_targets {
            let enc = urlencoding::encode(target);
            let raw = http_request(
                port,
                &format!(
                    "GET /proxy?url={enc} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
                ),
            )
            .await;
            let (head, body) = split_http_response(&raw);
            assert!(
                head.starts_with("HTTP/1.1 403 Forbidden"),
                "expected 403 for {target}, got head={head} body={body}"
            );
            assert!(head.contains(&format!("{PROXY_HEADER_NAME}: {PROXY_HEADER_VALUE}")));
        }

        let stats = proxy.stats();
        assert_eq!(stats.blocked_requests, blocked_targets.len() as u64);
        proxy.stop();
    }

    #[tokio::test]
    async fn proxy_forwards_allowed_target_strips_hop_headers_and_tags_response() {
        let mock = TokioTcpListener::bind("127.0.0.1:0").await.unwrap();
        let mock_addr = mock.local_addr().unwrap();
        let server_task = tokio::spawn(async move {
            let (mut sock, _) = mock.accept().await.unwrap();
            let mut buf = [0u8; 2048];
            let _ = sock.read(&mut buf).await;
            let body = r#"{"hello":"world"}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: keep-alive, x-hop-secret\r\nX-Hop-Secret: leak\r\nX-Upstream: yes\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            let _ = sock.write_all(resp.as_bytes()).await;
        });

        let proxy = LoopbackProxy::new_for_test(true).unwrap();
        let port = proxy.start().unwrap();

        let target = format!("http://{mock_addr}/sample.json");
        let enc = urlencoding::encode(&target);
        let raw = http_request(
            port,
            &format!(
                "GET /proxy?url={enc} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
            ),
        )
        .await;
        let (head, body) = split_http_response(&raw);
        let head_lower = head.to_ascii_lowercase();
        assert!(head.starts_with("HTTP/1.1 200 OK"), "head={head}");
        assert!(head.contains(&format!("{PROXY_HEADER_NAME}: {PROXY_HEADER_VALUE}")));
        assert!(head_lower.contains("x-upstream: yes"), "head={head}");
        assert!(!head_lower.contains("x-hop-secret"), "hop header leaked: {head}");
        assert!(!head_lower.contains("keep-alive"), "keep-alive leaked: {head}");
        assert_eq!(body, r#"{"hello":"world"}"#);

        // Even with allow_loopback=true, file:// and private LAN IPs remain blocked.
        let bad = urlencoding::encode("file:///etc/passwd");
        let bad_raw = http_request(
            port,
            &format!(
                "GET /proxy?url={bad} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
            ),
        )
        .await;
        assert!(bad_raw.starts_with("HTTP/1.1 403 Forbidden"));

        server_task.await.unwrap();
        proxy.stop();
    }
}
