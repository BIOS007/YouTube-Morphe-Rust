//! Pure-Rust Stream Inspector, Multi-Connection HTTP Range Downloader, and
//! lightweight ISO-BMFF (MP4 / fMP4) Inspector & Remuxer.
//!
//! Hard constraints:
//! - Zero external FFmpeg binary.
//! - Zero extra heavy crates (reuses workspace `reqwest`, `serde`, `tokio`).
//! - Never bypasses DRM or embeds scraped `innertube_api_key` / `po_token`.

use std::fs::{File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use reqwest::header::{ACCEPT_RANGES, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, RANGE};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::CoreError;

pub const DEFAULT_DOWNLOAD_CONNECTIONS: usize = 4;
pub const MAX_DOWNLOAD_CONNECTIONS: usize = 4;
pub const MIN_RANGE_SPLIT_BYTES: u64 = 256 * 1024; // 256 KiB

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamKind {
    Muxed,
    VideoOnly,
    AudioOnly,
    HlsMaster,
    HlsMedia,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamEntry {
    #[serde(default)]
    pub itag: Option<u32>,
    pub kind: StreamKind,
    pub url: String,
    pub mime_type: String,
    pub container: String,
    #[serde(default)]
    pub codecs: String,
    #[serde(default)]
    pub quality_label: String,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub fps: Option<u32>,
    #[serde(default)]
    pub bitrate_bps: Option<u64>,
    #[serde(default)]
    pub content_length: Option<u64>,
    #[serde(default)]
    pub supports_range: bool,
    pub source: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StreamReport {
    pub input: String,
    #[serde(default)]
    pub video_id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub author: String,
    pub source: String,
    pub streams: Vec<StreamEntry>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadProgress {
    pub state: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub file_path: String,
    #[serde(default)]
    pub file_name: String,
    #[serde(default)]
    pub total_bytes: u64,
    #[serde(default)]
    pub downloaded_bytes: u64,
    #[serde(default)]
    pub connections: usize,
    #[serde(default)]
    pub used_range: bool,
    #[serde(default)]
    pub container_summary: String,
    #[serde(default)]
    pub error: String,
}

impl Default for DownloadProgress {
    fn default() -> Self {
        Self {
            state: "idle".into(),
            url: String::new(),
            file_path: String::new(),
            file_name: String::new(),
            total_bytes: 0,
            downloaded_bytes: 0,
            connections: 0,
            used_range: false,
            container_summary: String::new(),
            error: String::new(),
        }
    }
}

/// Sanitizes a suggested download filename for Android shared storage.
pub fn sanitize_file_name(raw: &str, fallback: &str) -> String {
    let base = raw
        .trim()
        .rsplit(|c| c == '/' || c == '\\')
        .next()
        .unwrap_or("")
        .split('?')
        .next()
        .unwrap_or("")
        .split('#')
        .next()
        .unwrap_or("");
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches(|c| c == '.' || c == '_');
    if trimmed.is_empty() {
        fallback.to_string()
    } else if trimmed.len() > 96 {
        trimmed[..96].to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn validate_http_url(url: &str) -> Result<String, CoreError> {
    let trimmed = url.trim();
    if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        Ok(trimmed.to_string())
    } else {
        Err(CoreError::InvalidInput(
            "Only http:// and https:// URLs are supported".into(),
        ))
    }
}

fn is_youtube_watch_url(input: &str) -> bool {
    let lower = input.to_ascii_lowercase();
    lower.contains("youtube.com/watch")
        || lower.contains("youtu.be/")
        || lower.contains("youtube.com/shorts/")
        || lower.contains("youtube.com/live/")
}

fn guess_container(mime: &str, url: &str) -> String {
    let m = mime.to_ascii_lowercase();
    let u = url.to_ascii_lowercase();
    if m.contains("webm") || u.contains(".webm") {
        "webm".into()
    } else if m.contains("audio/mp4") || u.contains(".m4a") {
        "m4a".into()
    } else if m.contains("mpegurl") || u.contains(".m3u8") {
        "m3u8".into()
    } else if m.contains("audio/mpeg") || u.contains(".mp3") {
        "mp3".into()
    } else if m.contains("mp4") || u.contains(".mp4") {
        "mp4".into()
    } else {
        "bin".into()
    }
}

fn split_mime_and_codecs(raw_mime: &str) -> (String, String) {
    let mut parts = raw_mime.split(';');
    let mime = parts.next().unwrap_or("").trim().to_string();
    let mut codecs = String::new();
    for part in parts {
        let p = part.trim();
        if let Some(rest) = p.strip_prefix("codecs=") {
            codecs = rest.trim_matches('"').trim().to_string();
            break;
        }
    }
    (mime, codecs)
}

fn resolve_relative_url(base: &str, rel: &str) -> String {
    let r = rel.trim();
    if r.starts_with("http://") || r.starts_with("https://") {
        return r.to_string();
    }
    if r.starts_with('/') {
        if let Some(scheme_pos) = base.find("://") {
            let after_scheme = &base[scheme_pos + 3..];
            if let Some(slash) = after_scheme.find('/') {
                return format!("{}{r}", &base[..scheme_pos + 3 + slash]);
            }
            return format!("{base}{r}");
        }
    }
    if let Some(last_slash) = base.rfind('/') {
        let no_query = base.split('?').next().unwrap_or(base);
        let dir_end = no_query.rfind('/').unwrap_or(last_slash);
        format!("{}/{r}", &base[..dir_end])
    } else {
        r.to_string()
    }
}

/// Parses an InnerTube `player` response JSON (`streamingData.formats` + `adaptiveFormats`).
/// Skips ciphered/DRM entries without attempting bypass.
pub fn parse_streaming_data_json(raw_json: &str) -> Result<StreamReport, CoreError> {
    let root: Value = serde_json::from_str(raw_json)?;
    let mut report = StreamReport {
        input: "player_json".into(),
        source: "innertube_json".into(),
        ..Default::default()
    };

    if let Some(details) = root.get("videoDetails") {
        report.video_id = details
            .get("videoId")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        report.title = details
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        report.author = details
            .get("author")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
    }

    let streaming = root
        .get("streamingData")
        .ok_or_else(|| CoreError::MissingField("streamingData".into()))?;

    let mut skipped_cipher = 0usize;
    for (arr_key, adaptive) in [("formats", false), ("adaptiveFormats", true)] {
        let Some(items) = streaming.get(arr_key).and_then(Value::as_array) else {
            continue;
        };
        for item in items {
            let Some(url) = item.get("url").and_then(Value::as_str) else {
                if item.get("signatureCipher").is_some() || item.get("cipher").is_some() {
                    skipped_cipher += 1;
                }
                continue;
            };
            if !(url.starts_with("https://") || url.starts_with("http://")) {
                continue;
            }
            let raw_mime = item.get("mimeType").and_then(Value::as_str).unwrap_or("");
            let (mime_type, codecs) = split_mime_and_codecs(raw_mime);
            let is_audio = mime_type.starts_with("audio/");
            let is_video = mime_type.starts_with("video/");
            let kind = if !adaptive {
                StreamKind::Muxed
            } else if is_video {
                StreamKind::VideoOnly
            } else if is_audio {
                StreamKind::AudioOnly
            } else {
                StreamKind::Unknown
            };
            let content_length = item
                .get("contentLength")
                .and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok()));
            let width = item.get("width").and_then(Value::as_u64).map(|v| v as u32);
            let height = item.get("height").and_then(Value::as_u64).map(|v| v as u32);
            let fps = item.get("fps").and_then(Value::as_u64).map(|v| v as u32);
            let bitrate_bps = item.get("bitrate").and_then(Value::as_u64);
            let itag = item.get("itag").and_then(Value::as_u64).map(|v| v as u32);
            let quality_label = item
                .get("qualityLabel")
                .or_else(|| item.get("audioQuality"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let container = guess_container(&mime_type, url);

            report.streams.push(StreamEntry {
                itag,
                kind,
                url: url.to_string(),
                mime_type,
                container,
                codecs,
                quality_label,
                width,
                height,
                fps,
                bitrate_bps,
                content_length,
                supports_range: true,
                source: "innertube_json".into(),
            });
        }
    }

    if skipped_cipher > 0 {
        report.warnings.push(format!(
            "Skipped {skipped_cipher} ciphered/protected format(s) (no DRM/signature bypass)"
        ));
    }
    if let Some(hls_url) = streaming.get("hlsManifestUrl").and_then(Value::as_str) {
        if hls_url.starts_with("https://") || hls_url.starts_with("http://") {
            report.streams.push(StreamEntry {
                itag: None,
                kind: StreamKind::HlsMaster,
                url: hls_url.to_string(),
                mime_type: "application/vnd.apple.mpegurl".into(),
                container: "m3u8".into(),
                codecs: String::new(),
                quality_label: "HLS".into(),
                width: None,
                height: None,
                fps: None,
                bitrate_bps: None,
                content_length: None,
                supports_range: false,
                source: "innertube_json".into(),
            });
        }
    }

    Ok(report)
}

/// Parses an HLS `.m3u8` master or media playlist into `StreamEntry` items.
pub fn parse_hls_playlist(base_url: &str, body: &str) -> Result<Vec<StreamEntry>, CoreError> {
    if !body.contains("#EXTM3U") {
        return Err(CoreError::Parse("Missing #EXTM3U header".into()));
    }
    let mut entries = Vec::new();
    let lines: Vec<&str> = body.lines().map(str::trim).collect();
    let mut i = 0usize;
    while i < lines.len() {
        let line = lines[i];
        if let Some(attrs) = line.strip_prefix("#EXT-X-STREAM-INF:") {
            let mut bandwidth = None;
            let mut width = None;
            let mut height = None;
            let mut codecs = String::new();
            let mut fps = None;
            let mut quality_label = String::new();

            for kv in split_m3u8_attrs(attrs) {
                if let Some((k, v)) = kv.split_once('=') {
                    let key = k.trim().to_ascii_uppercase();
                    let val = v.trim().trim_matches('"');
                    match key.as_str() {
                        "BANDWIDTH" => bandwidth = val.parse::<u64>().ok(),
                        "RESOLUTION" => {
                            if let Some((w, h)) = val.split_once('x') {
                                width = w.parse::<u32>().ok();
                                height = h.parse::<u32>().ok();
                                if let Some(hh) = height {
                                    quality_label = format!("{hh}p");
                                }
                            }
                        }
                        "CODECS" => codecs = val.to_string(),
                        "FRAME-RATE" => fps = val.parse::<f64>().ok().map(|f| f.round() as u32),
                        _ => {}
                    }
                }
            }

            // Next non-empty non-comment line is the variant URL.
            let mut j = i + 1;
            while j < lines.len() && (lines[j].is_empty() || lines[j].starts_with('#')) {
                j += 1;
            }
            if j < lines.len() {
                let url = resolve_relative_url(base_url, lines[j]);
                entries.push(StreamEntry {
                    itag: None,
                    kind: StreamKind::HlsMaster,
                    url,
                    mime_type: "application/vnd.apple.mpegurl".into(),
                    container: "m3u8".into(),
                    codecs,
                    quality_label,
                    width,
                    height,
                    fps,
                    bitrate_bps: bandwidth,
                    content_length: None,
                    supports_range: false,
                    source: "hls_playlist".into(),
                });
                i = j;
            }
        } else if line.starts_with("#EXTINF:") {
            let mut j = i + 1;
            while j < lines.len() && (lines[j].is_empty() || lines[j].starts_with('#')) {
                j += 1;
            }
            if j < lines.len() {
                let url = resolve_relative_url(base_url, lines[j]);
                let container = guess_container("", &url);
                entries.push(StreamEntry {
                    itag: None,
                    kind: StreamKind::HlsMedia,
                    url,
                    mime_type: if container == "mp4" || container == "m4a" {
                        "video/mp4".into()
                    } else {
                        "video/mp2t".into()
                    },
                    container,
                    codecs: String::new(),
                    quality_label: "segment".into(),
                    width: None,
                    height: None,
                    fps: None,
                    bitrate_bps: None,
                    content_length: None,
                    supports_range: true,
                    source: "hls_media".into(),
                });
                i = j;
            }
        }
        i += 1;
    }
    Ok(entries)
}

fn split_m3u8_attrs(input: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut in_quotes = false;
    for (idx, ch) in input.char_indices() {
        match ch {
            '"' => in_quotes = !in_quotes,
            ',' if !in_quotes => {
                out.push(&input[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    if start < input.len() {
        out.push(&input[start..]);
    }
    out
}

#[derive(Clone)]
pub struct StreamEngine {
    http: Client,
    progress: Arc<Mutex<DownloadProgress>>,
    cancel_flag: Arc<AtomicBool>,
}

impl StreamEngine {
    pub fn new(timeout_ms: u64, connect_timeout_ms: u64) -> Result<Self, CoreError> {
        let http = Client::builder()
            .timeout(Duration::from_millis(timeout_ms.max(10_000)))
            .connect_timeout(Duration::from_millis(connect_timeout_ms.max(5_000)))
            .pool_max_idle_per_host(6)
            .pool_idle_timeout(Duration::from_secs(60))
            .tcp_keepalive(Duration::from_secs(30))
            .build()?;
        Ok(Self {
            http,
            progress: Arc::new(Mutex::new(DownloadProgress::default())),
            cancel_flag: Arc::new(AtomicBool::new(false)),
        })
    }

    pub fn status(&self) -> DownloadProgress {
        self.progress
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn cancel(&self) -> bool {
        self.cancel_flag.store(true, Ordering::SeqCst);
        if let Ok(mut g) = self.progress.lock() {
            if g.state == "downloading" || g.state == "remuxing" {
                g.state = "cancelled".into();
                return true;
            }
        }
        false
    }

    /// Inspects a direct HTTP(S) media URL, HLS `.m3u8` playlist, YouTube public URL (via oEmbed),
    /// or caller-supplied InnerTube `streamingData` JSON.
    pub async fn inspect(
        &self,
        input: &str,
        optional_player_json: Option<&str>,
    ) -> StreamReport {
        if let Some(raw_json) = optional_player_json {
            let trimmed = raw_json.trim();
            if !trimmed.is_empty() {
                return match parse_streaming_data_json(trimmed) {
                    Ok(mut rep) => {
                        rep.input = input.trim().to_string();
                        rep
                    }
                    Err(e) => StreamReport {
                        input: input.trim().to_string(),
                        source: "innertube_json".into(),
                        warnings: vec![e.to_string()],
                        ..Default::default()
                    },
                };
            }
        }

        let trimmed = input.trim();
        if trimmed.starts_with('{') {
            return match parse_streaming_data_json(trimmed) {
                Ok(rep) => rep,
                Err(e) => StreamReport {
                    input: "player_json".into(),
                    source: "innertube_json".into(),
                    warnings: vec![e.to_string()],
                    ..Default::default()
                },
            };
        }

        if let Err(e) = validate_http_url(trimmed) {
            return StreamReport {
                input: trimmed.to_string(),
                source: "invalid".into(),
                warnings: vec![e.to_string()],
                ..Default::default()
            };
        }

        if is_youtube_watch_url(trimmed) {
            let mut report = StreamReport {
                input: trimmed.to_string(),
                source: "youtube_oembed".into(),
                ..Default::default()
            };
            let oembed_url = format!(
                "https://www.youtube.com/oembed?url={}&format=json",
                urlencoding::encode(trimmed)
            );
            match self.http.get(&oembed_url).send().await {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(body) = resp.text().await {
                        if let Ok(json) = serde_json::from_str::<Value>(&body) {
                            report.title = json
                                .get("title")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            report.author = json
                                .get("author_name")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                        }
                    }
                }
                Ok(resp) => report.warnings.push(format!("oEmbed HTTP {}", resp.status().as_u16())),
                Err(e) => report.warnings.push(format!("oEmbed error: {e}")),
            }
            report.warnings.push(
                "Direct YouTube watch URLs need a player JSON or direct MP4/WebM/HLS URL (no DRM/signature bypass).".into(),
            );
            return report;
        }

        // HLS playlist check
        if trimmed.to_ascii_lowercase().contains(".m3u8") {
            let mut report = StreamReport {
                input: trimmed.to_string(),
                source: "hls_playlist".into(),
                ..Default::default()
            };
            match self.http.get(trimmed).send().await {
                Ok(resp) if resp.status().is_success() => match resp.text().await {
                    Ok(body) => match parse_hls_playlist(trimmed, &body) {
                        Ok(streams) => report.streams = streams,
                        Err(e) => report.warnings.push(e.to_string()),
                    },
                    Err(e) => report.warnings.push(format!("Read HLS error: {e}")),
                },
                Ok(resp) => report
                    .warnings
                    .push(format!("HLS HTTP {}", resp.status().as_u16())),
                Err(e) => report.warnings.push(format!("HLS fetch error: {e}")),
            }
            return report;
        }

        // Direct media URL probe via HEAD (with Range: bytes=0-0 fallback)
        self.probe_direct_url(trimmed).await
    }

    async fn probe_direct_url(&self, url: &str) -> StreamReport {
        let mut report = StreamReport {
            input: url.to_string(),
            source: "direct_http".into(),
            ..Default::default()
        };

        let mut content_type = String::new();
        let mut content_length: Option<u64> = None;
        let mut supports_range = false;

        let head_res = self.http.head(url).send().await;
        let mut need_range_probe = true;
        if let Ok(resp) = head_res {
            if resp.status().is_success() {
                content_type = resp
                    .headers()
                    .get(CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
                    .to_string();
                content_length = resp
                    .headers()
                    .get(CONTENT_LENGTH)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.parse::<u64>().ok());
                supports_range = resp
                    .headers()
                    .get(ACCEPT_RANGES)
                    .and_then(|v| v.to_str().ok())
                    .map(|s| s.eq_ignore_ascii_case("bytes"))
                    .unwrap_or(false);
                need_range_probe = content_length.is_none() || !supports_range;
            }
        }

        if need_range_probe {
            match self.http.get(url).header(RANGE, "bytes=0-0").send().await {
                Ok(resp) => {
                    let status = resp.status().as_u16();
                    if content_type.is_empty() {
                        content_type = resp
                            .headers()
                            .get(CONTENT_TYPE)
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("")
                            .to_string();
                    }
                    if status == 206 {
                        supports_range = true;
                        if let Some(cr) = resp
                            .headers()
                            .get(CONTENT_RANGE)
                            .and_then(|v| v.to_str().ok())
                        {
                            if let Some((_, total_s)) = cr.rsplit_once('/') {
                                if let Ok(total) = total_s.trim().parse::<u64>() {
                                    content_length = Some(total);
                                }
                            }
                        }
                    } else if content_length.is_none() && resp.status().is_success() {
                        content_length = resp
                            .headers()
                            .get(CONTENT_LENGTH)
                            .and_then(|v| v.to_str().ok())
                            .and_then(|s| s.parse::<u64>().ok());
                    } else if !resp.status().is_success() {
                        report.warnings.push(format!("Probe HTTP {status}"));
                    }
                }
                Err(e) => {
                    report.warnings.push(format!("Probe error: {e}"));
                    return report;
                }
            }
        }

        let (mime_type, codecs) = split_mime_and_codecs(&content_type);
        let container = guess_container(&mime_type, url);
        let kind = if mime_type.starts_with("audio/") || container == "m4a" || container == "mp3" {
            StreamKind::AudioOnly
        } else if container == "mp4" || container == "webm" {
            StreamKind::Muxed
        } else {
            StreamKind::Unknown
        };

        report.streams.push(StreamEntry {
            itag: None,
            kind,
            url: url.to_string(),
            mime_type: if mime_type.is_empty() {
                "application/octet-stream".into()
            } else {
                mime_type
            },
            container,
            codecs,
            quality_label: content_length
                .map(|b| format!("{:.2} MiB", b as f64 / (1024.0 * 1024.0)))
                .unwrap_or_else(|| "direct".into()),
            width: None,
            height: None,
            fps: None,
            bitrate_bps: None,
            content_length,
            supports_range,
            source: "direct_http".into(),
        });
        report
    }

    /// Downloads an HTTP(S) stream to `dest_path` using multi-connection Range requests
    /// (falling back cleanly to single-connection streaming if unsupported).
    pub async fn download_to_file(
        &self,
        url: &str,
        dest_path: &Path,
        requested_connections: usize,
    ) -> Result<DownloadProgress, CoreError> {
        let valid_url = validate_http_url(url)?;
        if let Some(parent) = dest_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let file_name = dest_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("media.bin")
            .to_string();
        let part_path = PathBuf::from(format!("{}.part", dest_path.to_string_lossy()));

        self.cancel_flag.store(false, Ordering::SeqCst);
        let conns = requested_connections.clamp(1, MAX_DOWNLOAD_CONNECTIONS);
        {
            let mut g = self.progress.lock().map_err(|_| CoreError::Storage("lock".into()))?;
            *g = DownloadProgress {
                state: "downloading".into(),
                url: valid_url.clone(),
                file_path: dest_path.to_string_lossy().to_string(),
                file_name,
                total_bytes: 0,
                downloaded_bytes: 0,
                connections: conns,
                used_range: false,
                container_summary: String::new(),
                error: String::new(),
            };
        }

        // Probe server range capability & content length.
        let (total_opt, supports_range) = self.probe_range_support(&valid_url).await;
        let use_multi = supports_range
            && total_opt.is_some_and(|t| t >= MIN_RANGE_SPLIT_BYTES)
            && conns > 1;

        let result = if use_multi {
            let total = total_opt.unwrap_or(0);
            if let Ok(mut g) = self.progress.lock() {
                g.total_bytes = total;
                g.used_range = true;
                g.connections = conns;
            }
            self.download_multi_range(&valid_url, &part_path, total, conns)
                .await
        } else {
            if let Ok(mut g) = self.progress.lock() {
                g.total_bytes = total_opt.unwrap_or(0);
                g.used_range = false;
                g.connections = 1;
            }
            self.download_single_stream(&valid_url, &part_path).await
        };

        match result {
            Ok(bytes_written) => {
                if self.cancel_flag.load(Ordering::SeqCst) {
                    let _ = std::fs::remove_file(&part_path);
                    let prog = self.mark_state("cancelled", "");
                    return Ok(prog);
                }
                if dest_path.exists() {
                    let _ = std::fs::remove_file(dest_path);
                }
                std::fs::rename(&part_path, dest_path)
                    .map_err(|e| CoreError::Storage(format!("rename part failed: {e}")))?;

                // Lightweight header-only ISO-BMFF inspection (reads <= 64 KiB).
                let summary = inspect_mp4_file_header(dest_path)
                    .map(|s| s.to_compact_string())
                    .unwrap_or_default();

                let mut g = self.progress.lock().map_err(|_| CoreError::Storage("lock".into()))?;
                g.state = "completed".into();
                g.downloaded_bytes = bytes_written;
                if g.total_bytes == 0 {
                    g.total_bytes = bytes_written;
                }
                g.container_summary = summary;
                Ok(g.clone())
            }
            Err(err) => {
                let _ = std::fs::remove_file(&part_path);
                let state = if self.cancel_flag.load(Ordering::SeqCst) {
                    "cancelled"
                } else {
                    "failed"
                };
                self.mark_state(state, &err.to_string());
                Err(err)
            }
        }
    }

    fn mark_state(&self, state: &str, err: &str) -> DownloadProgress {
        if let Ok(mut g) = self.progress.lock() {
            g.state = state.into();
            g.error = err.into();
            return g.clone();
        }
        DownloadProgress::default()
    }

    async fn probe_range_support(&self, url: &str) -> (Option<u64>, bool) {
        if let Ok(resp) = self.http.get(url).header(RANGE, "bytes=0-0").send().await {
            let status = resp.status().as_u16();
            if status == 206 {
                let total = resp
                    .headers()
                    .get(CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|cr| cr.rsplit_once('/').map(|(_, s)| s.trim().to_string()))
                    .and_then(|s| s.parse::<u64>().ok());
                return (total, true);
            }
            let len = resp
                .headers()
                .get(CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok());
            return (len, false);
        }
        (None, false)
    }

    async fn download_single_stream(&self, url: &str, part_path: &Path) -> Result<u64, CoreError> {
        let mut resp = self.http.get(url).send().await?;
        if !resp.status().is_success() {
            return Err(CoreError::HttpStatus {
                status: resp.status().as_u16(),
                message: "download failed".into(),
            });
        }
        if let Some(len) = resp
            .headers()
            .get(CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
        {
            if let Ok(mut g) = self.progress.lock() {
                g.total_bytes = len;
            }
        }

        let mut file = File::create(part_path)
            .map_err(|e| CoreError::Storage(format!("create part file: {e}")))?;
        let mut written = 0u64;
        while let Some(chunk) = resp.chunk().await? {
            if self.cancel_flag.load(Ordering::SeqCst) {
                return Err(CoreError::InvalidInput("cancelled".into()));
            }
            file.write_all(&chunk)
                .map_err(|e| CoreError::Storage(format!("write chunk: {e}")))?;
            written += chunk.len() as u64;
            if let Ok(mut g) = self.progress.lock() {
                g.downloaded_bytes = written;
            }
        }
        file.flush()
            .map_err(|e| CoreError::Storage(format!("flush: {e}")))?;
        Ok(written)
    }

    async fn download_multi_range(
        &self,
        url: &str,
        part_path: &Path,
        total_bytes: u64,
        conns: usize,
    ) -> Result<u64, CoreError> {
        // Pre-allocate destination part file.
        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .read(true)
            .truncate(true)
            .open(part_path)
            .map_err(|e| CoreError::Storage(format!("create part file: {e}")))?;
        file.set_len(total_bytes)
            .map_err(|e| CoreError::Storage(format!("preallocate part file: {e}")))?;
        drop(file);

        let chunk_size = total_bytes.div_ceil(conns as u64);
        let mut handles = Vec::with_capacity(conns);
        for i in 0..conns {
            let start = i as u64 * chunk_size;
            if start >= total_bytes {
                break;
            }
            let end = ((i + 1) as u64 * chunk_size - 1).min(total_bytes - 1);
            let client = self.http.clone();
            let u = url.to_string();
            let p = part_path.to_path_buf();
            let progress = Arc::clone(&self.progress);
            let cancel = Arc::clone(&self.cancel_flag);
            handles.push(tokio::spawn(async move {
                let range_hdr = format!("bytes={start}-{end}");
                let mut resp = client.get(&u).header(RANGE, range_hdr).send().await?;
                if resp.status().as_u16() != 206 {
                    return Err(CoreError::HttpStatus {
                        status: resp.status().as_u16(),
                        message: "server did not honor Range request".into(),
                    });
                }
                let mut f = OpenOptions::new()
                    .write(true)
                    .open(&p)
                    .map_err(|e| CoreError::Storage(format!("open part slice: {e}")))?;
                f.seek(SeekFrom::Start(start))
                    .map_err(|e| CoreError::Storage(format!("seek slice: {e}")))?;
                let mut written = 0u64;
                while let Some(buf) = resp.chunk().await? {
                    if cancel.load(Ordering::SeqCst) {
                        return Err(CoreError::InvalidInput("cancelled".into()));
                    }
                    f.write_all(&buf)
                        .map_err(|e| CoreError::Storage(format!("write slice: {e}")))?;
                    written += buf.len() as u64;
                    if let Ok(mut g) = progress.lock() {
                        g.downloaded_bytes += buf.len() as u64;
                    }
                }
                f.flush()
                    .map_err(|e| CoreError::Storage(format!("flush slice: {e}")))?;
                Ok::<u64, CoreError>(written)
            }));
        }

        let mut total_written = 0u64;
        for h in handles {
            let n = h
                .await
                .map_err(|e| CoreError::Storage(format!("range task join: {e}")))??;
            total_written += n;
        }
        Ok(total_written)
    }
}

// ---------------------------------------------------------------------------
// Pure-Rust ISO-BMFF (MP4 / fMP4) Inspector & Remuxer (zero FFmpeg binary)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Mp4Summary {
    pub major_brand: String,
    pub track_handlers: Vec<String>,
    pub has_moov: bool,
    pub has_moof: bool,
    pub mdat_bytes: u64,
    pub duration_ms: Option<u64>,
}

impl Mp4Summary {
    pub fn to_compact_string(&self) -> String {
        if self.major_brand.is_empty() && !self.has_moov && !self.has_moof {
            return String::new();
        }
        let kind = if self.has_moof { "fMP4" } else { "MP4" };
        let tracks = if self.track_handlers.is_empty() {
            "none".into()
        } else {
            self.track_handlers.join("+")
        };
        let dur = self
            .duration_ms
            .map(|ms| format!(" {:.1}s", ms as f64 / 1000.0))
            .unwrap_or_default();
        format!("{kind}({}) tracks=[{tracks}]{dur}", self.major_brand)
    }
}

#[derive(Debug, Clone)]
struct Mp4Box<'a> {
    kind: [u8; 4],
    offset: usize,
    header_len: usize,
    payload: &'a [u8],
}

fn read_u32_be(b: &[u8], off: usize) -> Option<u32> {
    let slice = b.get(off..off + 4)?;
    Some(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u64_be(b: &[u8], off: usize) -> Option<u64> {
    let slice = b.get(off..off + 8)?;
    Some(u64::from_be_bytes([
        slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
    ]))
}

fn iter_boxes(data: &[u8]) -> Vec<Mp4Box<'_>> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos + 8 <= data.len() {
        let Some(size32) = read_u32_be(data, pos) else {
            break;
        };
        let kind = [data[pos + 4], data[pos + 5], data[pos + 6], data[pos + 7]];
        let (header_len, total_len) = if size32 == 1 {
            let Some(size64) = read_u64_be(data, pos + 8) else {
                break;
            };
            let Some(tl) = usize::try_from(size64).ok() else {
                break;
            };
            (16usize, tl)
        } else if size32 == 0 {
            (8usize, data.len() - pos)
        } else {
            (8usize, size32 as usize)
        };
        if total_len < header_len || pos + total_len > data.len() {
            break;
        }
        let payload = &data[pos + header_len..pos + total_len];
        out.push(Mp4Box {
            kind,
            offset: pos,
            header_len,
            payload,
        });
        pos += total_len;
    }
    out
}

fn make_box(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let total = (8u32).saturating_add(payload.len() as u32);
    let mut out = Vec::with_capacity(8 + payload.len());
    out.extend_from_slice(&total.to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(payload);
    out
}

/// Header-only reader for downloaded files (reads up to 64 KiB so large MP4s stay zero-copy).
pub fn inspect_mp4_file_header(path: &Path) -> Option<Mp4Summary> {
    use std::io::Read;
    let mut f = File::open(path).ok()?;
    let mut buf = vec![0u8; 64 * 1024];
    let n = f.read(&mut buf).ok()?;
    buf.truncate(n);
    let summary = inspect_mp4_bytes(&buf);
    if summary.major_brand.is_empty() && !summary.has_moov && !summary.has_moof {
        None
    } else {
        Some(summary)
    }
}

/// Inspects ISO-BMFF (MP4/fMP4) bytes safely with zero panics.
pub fn inspect_mp4_bytes(bytes: &[u8]) -> Mp4Summary {
    let mut summary = Mp4Summary::default();
    for b in iter_boxes(bytes) {
        match &b.kind {
            b"ftyp" => {
                if b.payload.len() >= 4 {
                    summary.major_brand =
                        String::from_utf8_lossy(&b.payload[..4]).trim().to_string();
                }
            }
            b"moof" => summary.has_moof = true,
            b"mdat" => summary.mdat_bytes += b.payload.len() as u64,
            b"moov" => {
                summary.has_moov = true;
                for child in iter_boxes(b.payload) {
                    if &child.kind == b"mvhd" && child.payload.len() >= 20 {
                        let version = child.payload[0];
                        if version == 0 && child.payload.len() >= 20 {
                            let ts = read_u32_be(child.payload, 12).unwrap_or(0) as u64;
                            let dur = read_u32_be(child.payload, 16).unwrap_or(0) as u64;
                            if ts > 0 {
                                summary.duration_ms = Some((dur * 1000) / ts);
                            }
                        } else if version == 1 && child.payload.len() >= 32 {
                            let ts = read_u32_be(child.payload, 20).unwrap_or(0) as u64;
                            let dur = read_u64_be(child.payload, 24).unwrap_or(0);
                            if ts > 0 {
                                summary.duration_ms = Some((dur * 1000) / ts);
                            }
                        }
                    } else if &child.kind == b"trak" {
                        if let Some(hdlr) = find_track_handler(child.payload) {
                            summary.track_handlers.push(hdlr);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    summary
}

fn find_track_handler(trak_payload: &[u8]) -> Option<String> {
    for b in iter_boxes(trak_payload) {
        if &b.kind == b"mdia" {
            for m in iter_boxes(b.payload) {
                if &m.kind == b"hdlr" && m.payload.len() >= 12 {
                    return Some(String::from_utf8_lossy(&m.payload[8..12]).to_string());
                }
            }
        }
    }
    None
}

/// Pure-Rust fMP4 segment concatenator: validates `ftyp`/`moov` in init segment and
/// appends media segments (`moof` + `mdat`) without invoking FFmpeg.
pub fn concat_fmp4_segments(
    init_segment: &[u8],
    media_segments: &[&[u8]],
) -> Result<Vec<u8>, CoreError> {
    let init = inspect_mp4_bytes(init_segment);
    if !init.has_moov {
        return Err(CoreError::Parse("fMP4 init segment missing moov box".into()));
    }
    let total_len: usize =
        init_segment.len() + media_segments.iter().map(|s| s.len()).sum::<usize>();
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(init_segment);
    for (idx, seg) in media_segments.iter().enumerate() {
        let info = inspect_mp4_bytes(seg);
        if !info.has_moof {
            return Err(CoreError::Parse(format!(
                "fMP4 media segment #{idx} missing moof box"
            )));
        }
        out.extend_from_slice(seg);
    }
    Ok(out)
}

/// Recursively shifts `stco` / `co64` chunk offsets inside an ISO-BMFF container box
/// by `delta` (signed byte offset) and optionally updates `tkhd` track_id.
fn rewrite_trak_offsets(trak_payload: &[u8], delta: i64, new_track_id: u32) -> Result<Vec<u8>, CoreError> {
    let mut out = Vec::with_capacity(trak_payload.len());
    for b in iter_boxes(trak_payload) {
        match &b.kind {
            b"tkhd" => {
                let mut p = b.payload.to_vec();
                if !p.is_empty() {
                    let version = p[0];
                    let id_off = if version == 1 { 20 } else { 12 };
                    if p.len() >= id_off + 4 {
                        p[id_off..id_off + 4].copy_from_slice(&new_track_id.to_be_bytes());
                    }
                }
                out.extend_from_slice(&make_box(&b.kind, &p));
            }
            b"mdia" | b"minf" | b"stbl" => {
                let inner = rewrite_trak_offsets(b.payload, delta, new_track_id)?;
                out.extend_from_slice(&make_box(&b.kind, &inner));
            }
            b"stco" => {
                let mut p = b.payload.to_vec();
                if p.len() >= 8 {
                    let count = read_u32_be(&p, 4).unwrap_or(0) as usize;
                    if p.len() < 8 + count * 4 {
                        return Err(CoreError::Parse("truncated stco box".into()));
                    }
                    for i in 0..count {
                        let off = 8 + i * 4;
                        let old_val = read_u32_be(&p, off).unwrap_or(0) as i64;
                        let new_val = old_val.checked_add(delta).ok_or_else(|| {
                            CoreError::Parse("stco offset overflow".into())
                        })?;
                        if new_val < 0 || new_val > u32::MAX as i64 {
                            return Err(CoreError::Parse("stco offset out of u32 range".into()));
                        }
                        p[off..off + 4].copy_from_slice(&(new_val as u32).to_be_bytes());
                    }
                }
                out.extend_from_slice(&make_box(&b.kind, &p));
            }
            b"co64" => {
                let mut p = b.payload.to_vec();
                if p.len() >= 8 {
                    let count = read_u32_be(&p, 4).unwrap_or(0) as usize;
                    if p.len() < 8 + count * 8 {
                        return Err(CoreError::Parse("truncated co64 box".into()));
                    }
                    for i in 0..count {
                        let off = 8 + i * 8;
                        let old_val = read_u64_be(&p, off).unwrap_or(0) as i128;
                        let new_val = old_val + delta as i128;
                        if new_val < 0 || new_val > u64::MAX as i128 {
                            return Err(CoreError::Parse("co64 offset out of u64 range".into()));
                        }
                        p[off..off + 8].copy_from_slice(&(new_val as u64).to_be_bytes());
                    }
                }
                out.extend_from_slice(&make_box(&b.kind, &p));
            }
            _ => {
                out.extend_from_slice(&make_box(&b.kind, b.payload));
            }
        }
    }
    Ok(out)
}

/// Pure-Rust minimal two-track MP4 remuxer: combines the `vide` track from `video_mp4`
/// and the `soun` track from `audio_mp4` into a single interleaved `ftyp + moov + mdat` MP4,
/// rewriting `stco`/`co64` chunk offsets and `tkhd`/`mvhd` track IDs with zero FFmpeg.
pub fn remux_mp4_tracks(video_mp4: &[u8], audio_mp4: &[u8]) -> Result<Vec<u8>, CoreError> {
    fn extract_parts(data: &[u8], want_handler: &str) -> Result<(Vec<u8>, Vec<u8>, Vec<u8>, usize, Vec<u8>), CoreError> {
        let mut ftyp_box = Vec::new();
        let mut mvhd_payload = Vec::new();
        let mut target_trak = None;
        let mut mdat_payload = Vec::new();
        let mut mdat_payload_start = 0usize;

        for b in iter_boxes(data) {
            match &b.kind {
                b"ftyp" if ftyp_box.is_empty() => ftyp_box = make_box(b"ftyp", b.payload),
                b"mdat" => {
                    if mdat_payload.is_empty() {
                        mdat_payload_start = b.offset + b.header_len;
                    }
                    mdat_payload.extend_from_slice(b.payload);
                }
                b"moov" => {
                    for child in iter_boxes(b.payload) {
                        if &child.kind == b"mvhd" && mvhd_payload.is_empty() {
                            mvhd_payload = child.payload.to_vec();
                        } else if &child.kind == b"trak"
                            && find_track_handler(child.payload).as_deref() == Some(want_handler)
                        {
                            target_trak = Some(child.payload.to_vec());
                        }
                    }
                }
                _ => {}
            }
        }
        let trak = target_trak.ok_or_else(|| {
            CoreError::Parse(format!("missing '{want_handler}' track in MP4 input"))
        })?;
        if mdat_payload.is_empty() {
            return Err(CoreError::Parse("MP4 input missing mdat payload".into()));
        }
        Ok((ftyp_box, mvhd_payload, trak, mdat_payload_start, mdat_payload))
    }

    let (ftyp_v, mut mvhd, v_trak, v_mdat_orig, v_mdat) = extract_parts(video_mp4, "vide")?;
    let (_, _, a_trak, a_mdat_orig, a_mdat) = extract_parts(audio_mp4, "soun")?;

    let ftyp = if !ftyp_v.is_empty() {
        ftyp_v
    } else {
        make_box(b"ftyp", b"isom\x00\x00\x02\x00isomiso2mp41")
    };

    if mvhd.len() >= 100 {
        // Set next_track_ID = 3 (v0 layout: last 4 bytes of 100-byte mvhd).
        let off = if mvhd[0] == 1 { 108 } else { 96 };
        if mvhd.len() >= off + 4 {
            mvhd[off..off + 4].copy_from_slice(&3u32.to_be_bytes());
        }
    }
    let mvhd_box = make_box(b"mvhd", &mvhd);

    // First pass computes exact `moov` size so `mdat` payload start offset is exact.
    let v_trak_dummy = rewrite_trak_offsets(&v_trak, 0, 1)?;
    let a_trak_dummy = rewrite_trak_offsets(&a_trak, 0, 2)?;
    let mut moov_len = 8 + mvhd_box.len() + 8 + v_trak_dummy.len() + 8 + a_trak_dummy.len();
    let new_v_mdat_start = ftyp.len() + moov_len + 8;
    let new_a_mdat_start = new_v_mdat_start + v_mdat.len();

    let v_delta = new_v_mdat_start as i64 - v_mdat_orig as i64;
    let a_delta = new_a_mdat_start as i64 - a_mdat_orig as i64;

    let v_trak_fixed = make_box(b"trak", &rewrite_trak_offsets(&v_trak, v_delta, 1)?);
    let a_trak_fixed = make_box(b"trak", &rewrite_trak_offsets(&a_trak, a_delta, 2)?);

    let mut moov_payload = Vec::with_capacity(mvhd_box.len() + v_trak_fixed.len() + a_trak_fixed.len());
    moov_payload.extend_from_slice(&mvhd_box);
    moov_payload.extend_from_slice(&v_trak_fixed);
    moov_payload.extend_from_slice(&a_trak_fixed);
    let moov_box = make_box(b"moov", &moov_payload);
    moov_len = moov_box.len();
    debug_assert_eq!(ftyp.len() + moov_len + 8, new_v_mdat_start);

    let mut mdat_payload = Vec::with_capacity(v_mdat.len() + a_mdat.len());
    mdat_payload.extend_from_slice(&v_mdat);
    mdat_payload.extend_from_slice(&a_mdat);
    let mdat_box = make_box(b"mdat", &mdat_payload);

    let mut out = Vec::with_capacity(ftyp.len() + moov_box.len() + mdat_box.len());
    out.extend_from_slice(&ftyp);
    out.extend_from_slice(&moov_box);
    out.extend_from_slice(&mdat_box);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    fn build_synthetic_mp4(handler: &[u8; 4], mdat_data: &[u8]) -> Vec<u8> {
        let ftyp = make_box(b"ftyp", b"isom\x00\x00\x02\x00isommp41");

        let mut mvhd = vec![0u8; 100];
        mvhd[12..16].copy_from_slice(&1000u32.to_be_bytes()); // timescale=1000
        mvhd[16..20].copy_from_slice(&5000u32.to_be_bytes()); // duration=5000ms
        mvhd[96..100].copy_from_slice(&2u32.to_be_bytes());
        let mvhd_box = make_box(b"mvhd", &mvhd);

        let mut tkhd = vec![0u8; 84];
        tkhd[12..16].copy_from_slice(&1u32.to_be_bytes());
        let tkhd_box = make_box(b"tkhd", &tkhd);

        let mut hdlr = vec![0u8; 24];
        hdlr[8..12].copy_from_slice(handler);
        let hdlr_box = make_box(b"hdlr", &hdlr);

        // Compute stco after laying out moov length once.
        let make_trak = |chunk_off: u32| {
            let mut stco = vec![0u8; 12];
            stco[4..8].copy_from_slice(&1u32.to_be_bytes());
            stco[8..12].copy_from_slice(&chunk_off.to_be_bytes());
            let stbl = make_box(b"stbl", &make_box(b"stco", &stco));
            let minf = make_box(b"minf", &stbl);
            let mut mdia_p = Vec::new();
            mdia_p.extend_from_slice(&hdlr_box);
            mdia_p.extend_from_slice(&minf);
            let mdia = make_box(b"mdia", &mdia_p);
            let mut trak_p = Vec::new();
            trak_p.extend_from_slice(&tkhd_box);
            trak_p.extend_from_slice(&mdia);
            make_box(b"trak", &trak_p)
        };

        let trak0 = make_trak(0);
        let mut moov0_p = Vec::new();
        moov0_p.extend_from_slice(&mvhd_box);
        moov0_p.extend_from_slice(&trak0);
        let moov0 = make_box(b"moov", &moov0_p);
        let mdat_start = (ftyp.len() + moov0.len() + 8) as u32;

        let trak = make_trak(mdat_start);
        let mut moov_p = Vec::new();
        moov_p.extend_from_slice(&mvhd_box);
        moov_p.extend_from_slice(&trak);
        let moov = make_box(b"moov", &moov_p);
        let mdat = make_box(b"mdat", mdat_data);

        let mut out = Vec::new();
        out.extend_from_slice(&ftyp);
        out.extend_from_slice(&moov);
        out.extend_from_slice(&mdat);
        out
    }

    fn find_first_stco_offset(mp4: &[u8], want_handler: &str) -> Option<u32> {
        for b in iter_boxes(mp4) {
            if &b.kind == b"moov" {
                for c in iter_boxes(b.payload) {
                    if &c.kind == b"trak" && find_track_handler(c.payload).as_deref() == Some(want_handler) {
                        for t in iter_boxes(c.payload) {
                            if &t.kind == b"mdia" {
                                for m in iter_boxes(t.payload) {
                                    if &m.kind == b"minf" {
                                        for s in iter_boxes(m.payload) {
                                            if &s.kind == b"stbl" {
                                                for k in iter_boxes(s.payload) {
                                                    if &k.kind == b"stco" && k.payload.len() >= 12 {
                                                        return read_u32_be(k.payload, 8);
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        None
    }

    #[test]
    fn parses_innertube_streaming_data_formats_and_adaptive() {
        let json = r#"{
            "videoDetails": {"videoId":"aqz-KE-bpKQ","title":"Big Buck Bunny","author":"Blender"},
            "streamingData": {
                "formats": [
                    {"itag":18,"url":"https://example.com/v18.mp4","mimeType":"video/mp4; codecs=\"avc1.42001E, mp4a.40.2\"","qualityLabel":"360p","width":640,"height":360,"bitrate":500000,"contentLength":"123456"}
                ],
                "adaptiveFormats": [
                    {"itag":137,"url":"https://example.com/v137.mp4","mimeType":"video/mp4; codecs=\"avc1.640028\"","qualityLabel":"1080p","width":1920,"height":1080,"fps":30,"bitrate":3000000},
                    {"itag":140,"url":"https://example.com/a140.m4a","mimeType":"audio/mp4; codecs=\"mp4a.40.2\"","audioQuality":"AUDIO_QUALITY_MEDIUM","bitrate":128000},
                    {"itag":247,"signatureCipher":"s=xyz","mimeType":"video/webm; codecs=\"vp9\""}
                ],
                "hlsManifestUrl":"https://example.com/master.m3u8"
            }
        }"#;
        let rep = parse_streaming_data_json(json).unwrap();
        assert_eq!(rep.video_id, "aqz-KE-bpKQ");
        assert_eq!(rep.title, "Big Buck Bunny");
        assert_eq!(rep.streams.len(), 4); // 1 muxed + 1 video + 1 audio + 1 HLS
        assert_eq!(rep.streams[0].kind, StreamKind::Muxed);
        assert_eq!(rep.streams[1].kind, StreamKind::VideoOnly);
        assert_eq!(rep.streams[2].kind, StreamKind::AudioOnly);
        assert_eq!(rep.streams[3].kind, StreamKind::HlsMaster);
        assert_eq!(rep.warnings.len(), 1);
        assert!(rep.warnings[0].contains("Skipped 1"));
    }

    #[test]
    fn parses_hls_master_playlist_with_relative_urls() {
        let m3u8 = "#EXTM3U\n\
            #EXT-X-STREAM-INF:BANDWIDTH=2500000,RESOLUTION=1280x720,FRAME-RATE=60.0,CODECS=\"avc1.4d401f,mp4a.40.2\"\n\
            720p/index.m3u8\n\
            #EXT-X-STREAM-INF:BANDWIDTH=800000,RESOLUTION=640x360\n\
            /abs/360p.m3u8\n";
        let streams = parse_hls_playlist("https://cdn.example.com/media/master.m3u8", m3u8).unwrap();
        assert_eq!(streams.len(), 2);
        assert_eq!(streams[0].url, "https://cdn.example.com/media/720p/index.m3u8");
        assert_eq!(streams[0].quality_label, "720p");
        assert_eq!(streams[0].fps, Some(60));
        assert_eq!(streams[1].url, "https://cdn.example.com/abs/360p.m3u8");
        assert_eq!(streams[1].width, Some(640));
    }

    #[test]
    fn pure_rust_mp4_inspect_fmp4_concat_and_two_track_remux() {
        let vid_payload = b"VIDEO_FRAME_BYTES_1234";
        let aud_payload = b"AUDIO_FRAME_BYTES_567890";
        let vid_mp4 = build_synthetic_mp4(b"vide", vid_payload);
        let aud_mp4 = build_synthetic_mp4(b"soun", aud_payload);

        let v_info = inspect_mp4_bytes(&vid_mp4);
        assert!(v_info.has_moov);
        assert_eq!(v_info.major_brand, "isom");
        assert_eq!(v_info.track_handlers, vec!["vide"]);
        assert_eq!(v_info.duration_ms, Some(5000));

        let remuxed = remux_mp4_tracks(&vid_mp4, &aud_mp4).unwrap();
        let r_info = inspect_mp4_bytes(&remuxed);
        assert!(r_info.has_moov);
        assert_eq!(r_info.track_handlers, vec!["vide", "soun"]);
        assert_eq!(r_info.mdat_bytes, (vid_payload.len() + aud_payload.len()) as u64);

        let v_off = find_first_stco_offset(&remuxed, "vide").unwrap() as usize;
        let a_off = find_first_stco_offset(&remuxed, "soun").unwrap() as usize;
        assert_eq!(&remuxed[v_off..v_off + vid_payload.len()], vid_payload);
        assert_eq!(&remuxed[a_off..a_off + aud_payload.len()], aud_payload);

        // Verify fMP4 concatenator
        let seg = [make_box(b"moof", b"mfhd"), make_box(b"mdat", b"frag1")].concat();
        let fmp4 = concat_fmp4_segments(&vid_mp4, &[seg.as_slice()]).unwrap();
        assert!(inspect_mp4_bytes(&fmp4).has_moof);
    }

    #[tokio::test]
    async fn multiconnection_range_download_and_single_stream_fallback() {
        // Build deterministic 320 KiB payload (> MIN_RANGE_SPLIT_BYTES = 256 KiB).
        let payload: Vec<u8> = (0..(320 * 1024)).map(|i| (i % 251) as u8).collect();
        let data = Arc::new(payload.clone());

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server_data = Arc::clone(&data);
        let server = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let d = Arc::clone(&server_data);
                tokio::spawn(async move {
                    let mut buf = [0u8; 2048];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first_line = req.lines().next().unwrap_or("");
                    let allow_range = first_line.contains("/range.bin");

                    let range_hdr = req
                        .lines()
                        .find(|l| l.to_ascii_lowercase().starts_with("range:"))
                        .and_then(|l| l.split_once(':').map(|(_, v)| v.trim().to_string()));

                    if allow_range {
                        if let Some(rh) = range_hdr {
                            if let Some(spec) = rh.strip_prefix("bytes=") {
                                if let Some((s_str, e_str)) = spec.split_once('-') {
                                    let s = s_str.parse::<usize>().unwrap_or(0);
                                    let e = e_str.parse::<usize>().unwrap_or(d.len() - 1).min(d.len() - 1);
                                    let slice = &d[s..=e];
                                    let hdr = format!(
                                        "HTTP/1.1 206 Partial Content\r\nContent-Type: video/mp4\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {s}-{e}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                        d.len(),
                                        slice.len()
                                    );
                                    let _ = sock.write_all(hdr.as_bytes()).await;
                                    let _ = sock.write_all(slice).await;
                                    return;
                                }
                            }
                        }
                    }
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        d.len()
                    );
                    let _ = sock.write_all(hdr.as_bytes()).await;
                    let _ = sock.write_all(&d).await;
                });
            }
        });

        let engine = StreamEngine::new(10_000, 5_000).unwrap();
        let tmp_dir = std::env::temp_dir().join(format!("ytforge_dl_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp_dir);

        // 1. Multi-connection Range download
        let range_url = format!("http://{addr}/range.bin");
        let range_out = tmp_dir.join("range.bin");
        let prog1 = engine.download_to_file(&range_url, &range_out, 4).await.unwrap();
        assert_eq!(prog1.state, "completed");
        assert!(prog1.used_range);
        assert_eq!(prog1.connections, 4);
        assert_eq!(std::fs::read(&range_out).unwrap(), payload);

        // 2. Single-stream fallback (server ignores Range header)
        let plain_url = format!("http://{addr}/plain.bin");
        let plain_out = tmp_dir.join("plain.bin");
        let prog2 = engine.download_to_file(&plain_url, &plain_out, 4).await.unwrap();
        assert_eq!(prog2.state, "completed");
        assert!(!prog2.used_range);
        assert_eq!(prog2.connections, 1);
        assert_eq!(std::fs::read(&plain_out).unwrap(), payload);

        // 3. Direct URL probe reports range capability accurately
        let rep = engine.inspect(&range_url, None).await;
        assert_eq!(rep.streams.len(), 1);
        assert!(rep.streams[0].supports_range);
        assert_eq!(rep.streams[0].content_length, Some(payload.len() as u64));

        server.abort();
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
