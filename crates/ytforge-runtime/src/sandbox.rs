//! QuickJS sandbox executor enforcing `// @permissions` capability grants.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use rquickjs::{Context, Function, Object, Runtime, Value};
use serde::{Deserialize, Serialize};
use ytforge_core::cache::CacheStore;
use ytforge_core::error::CoreError;
use ytforge_core::registry::ensure_https_url;

use crate::permissions::PluginHeader;

const QUICKJS_MEMORY_LIMIT_BYTES: usize = 8 * 1024 * 1024;
const QUICKJS_MAX_STACK_BYTES: usize = 512 * 1024;
const PLUGIN_STORAGE_TTL_SECS: i64 = 0; // persistent
const MAX_HTTP_BODY_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PluginRunOutput {
    pub plugin_id: String,
    pub ok: bool,
    pub note: Option<String>,
    pub toast: Option<String>,
    pub logs: Vec<String>,
    pub error: Option<String>,
}

fn check_public_host(url: &reqwest::Url) -> Result<(), CoreError> {
    if let Some(host) = url.host_str() {
        let lower = host.to_ascii_lowercase();
        if lower == "localhost"
            || lower.ends_with(".local")
            || lower == "127.0.0.1"
            || lower == "::1"
        {
            return Err(CoreError::Security("private/loopback host blocked".into()));
        }
        if let Ok(ip) = host.parse::<std::net::IpAddr>() {
            match ip {
                std::net::IpAddr::V4(v4)
                    if v4.is_private()
                        || v4.is_loopback()
                        || v4.is_link_local()
                        || v4.is_unspecified() =>
                {
                    return Err(CoreError::Security("private IPv4 blocked".into()));
                }
                std::net::IpAddr::V6(v6) if v6.is_loopback() || v6.is_unspecified() => {
                    return Err(CoreError::Security("private IPv6 blocked".into()));
                }
                _ => {}
            }
        }
    }
    Ok(())
}

fn execute_http_get(raw_url: &str) -> Result<String, String> {
    let url = ensure_https_url(raw_url).map_err(|e| e.to_string())?;
    check_public_host(&url).map_err(|e| e.to_string())?;

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("http runtime: {e}"))?;

    rt.block_on(async move {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(6))
            .connect_timeout(Duration::from_secs(4))
            .build()
            .map_err(|e| e.to_string())?;
        let resp = client.get(url).send().await.map_err(|e| e.to_string())?;
        let status = resp.status();
        let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
        if bytes.len() > MAX_HTTP_BODY_BYTES {
            return Err("response exceeds 256 KB limit".to_string());
        }
        if !status.is_success() {
            return Err(format!("HTTP {status}"));
        }
        String::from_utf8(bytes.to_vec()).map_err(|_| "response is not valid UTF-8".to_string())
    })
}

pub fn run_plugin_hook(
    header: &PluginHeader,
    source: &str,
    hook_name: &str,
    video_ctx_json: Option<&str>,
    cache: Arc<CacheStore>,
) -> PluginRunOutput {
    let logs = Arc::new(Mutex::new(Vec::<String>::new()));
    let toast_out = Arc::new(Mutex::new(None::<String>));
    let storage_ns = format!("plugin:{}", header.id);

    let rt = match Runtime::new() {
        Ok(r) => r,
        Err(e) => {
            return PluginRunOutput {
                plugin_id: header.id.clone(),
                ok: false,
                error: Some(format!("QuickJS runtime init failed: {e}")),
                ..Default::default()
            };
        }
    };
    rt.set_memory_limit(QUICKJS_MEMORY_LIMIT_BYTES);
    rt.set_max_stack_size(QUICKJS_MAX_STACK_BYTES);

    let ctx = match Context::full(&rt) {
        Ok(c) => c,
        Err(e) => {
            return PluginRunOutput {
                plugin_id: header.id.clone(),
                ok: false,
                error: Some(format!("QuickJS context init failed: {e}")),
                ..Default::default()
            };
        }
    };

    let result: Result<Option<String>, String> = ctx.with(|ctx| {
        let globals = ctx.globals();
        let host = Object::new(ctx.clone()).map_err(|e| e.to_string())?;

        // Always available: plugin metadata & log sink
        host.set("id", header.id.as_str()).map_err(|e| e.to_string())?;
        host.set("version", header.version.as_str())
            .map_err(|e| e.to_string())?;
        {
            let logs_ref = Arc::clone(&logs);
            let f = Function::new(ctx.clone(), move |msg: String| {
                if let Ok(mut guard) = logs_ref.lock() {
                    if guard.len() < 32 {
                        guard.push(msg);
                    }
                }
            })
            .map_err(|e| e.to_string())?;
            host.set("log", f).map_err(|e| e.to_string())?;
        }

        // Capability: ui_toast
        if header.has("ui_toast") {
            let toast_ref = Arc::clone(&toast_out);
            let f = Function::new(ctx.clone(), move |msg: String| {
                if let Ok(mut guard) = toast_ref.lock() {
                    *guard = Some(msg);
                }
            })
            .map_err(|e| e.to_string())?;
            host.set("toast", f).map_err(|e| e.to_string())?;
        }

        // Capability: storage (scoped to plugin:<id>)
        if header.has("storage") {
            let c_get = Arc::clone(&cache);
            let ns_get = storage_ns.clone();
            let fg = Function::new(ctx.clone(), move |key: String| -> Option<String> {
                c_get.get_raw_fresh(&ns_get, &key).ok().flatten()
            })
            .map_err(|e| e.to_string())?;
            host.set("storageGet", fg).map_err(|e| e.to_string())?;

            let c_set = Arc::clone(&cache);
            let ns_set = storage_ns.clone();
            let fs = Function::new(ctx.clone(), move |key: String, val: String| -> bool {
                c_set
                    .put_raw(&ns_set, &key, &val, PLUGIN_STORAGE_TTL_SECS)
                    .is_ok()
            })
            .map_err(|e| e.to_string())?;
            host.set("storageSet", fs).map_err(|e| e.to_string())?;
        }

        // Capability: player_read
        if header.has("player_read") {
            let snapshot = video_ctx_json.unwrap_or("{}").to_string();
            let fp = Function::new(ctx.clone(), move || -> String { snapshot.clone() })
                .map_err(|e| e.to_string())?;
            host.set("getVideoContext", fp).map_err(|e| e.to_string())?;
        }

        // Capability: http_public
        if header.has("http_public") {
            let fh = Function::new(ctx.clone(), move |url: String| -> String {
                match execute_http_get(&url) {
                    Ok(body) => serde_json::json!({"ok": true, "body": body}).to_string(),
                    Err(err) => serde_json::json!({"ok": false, "error": err}).to_string(),
                }
            })
            .map_err(|e| e.to_string())?;
            host.set("httpGet", fh).map_err(|e| e.to_string())?;
        }

        globals.set("ytforge", host).map_err(|e| e.to_string())?;

        // Evaluate plugin source
        ctx.eval::<(), _>(source)
            .map_err(|e| format!("eval error: {e}"))?;

        let plugin_val: Value = globals
            .get("ytforgePlugin")
            .map_err(|e| format!("missing ytforgePlugin: {e}"))?;
        let Some(plugin_obj) = plugin_val.as_object() else {
            return Ok(None);
        };
        let hook_val: Value = plugin_obj.get(hook_name).map_err(|e| e.to_string())?;
        let Some(func) = hook_val.as_function() else {
            return Ok(None);
        };

        let ret: Value = match (hook_name, video_ctx_json) {
            ("onVideoLookup", Some(json_arg)) if header.has("player_read") => func
                .call((json_arg.to_string(),))
                .map_err(|e| format!("hook '{hook_name}' error: {e}"))?,
            _ => func
                .call(())
                .map_err(|e| format!("hook '{hook_name}' error: {e}"))?,
        };

        if ret.is_string() {
            Ok(ret.as_string().and_then(|s| s.to_string().ok()))
        } else if ret.is_undefined() || ret.is_null() {
            Ok(None)
        } else if let Ok(Some(json)) = ctx.json_stringify(ret) {
            Ok(json.to_string().ok())
        } else {
            Ok(None)
        }
    });

    let collected_logs = logs.lock().map(|g| g.clone()).unwrap_or_default();
    let collected_toast = toast_out.lock().ok().and_then(|g| g.clone());

    match result {
        Ok(note) => PluginRunOutput {
            plugin_id: header.id.clone(),
            ok: true,
            note,
            toast: collected_toast,
            logs: collected_logs,
            error: None,
        },
        Err(err) => PluginRunOutput {
            plugin_id: header.id.clone(),
            ok: false,
            note: None,
            toast: collected_toast,
            logs: collected_logs,
            error: Some(err),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::permissions::parse_plugin_header;

    #[test]
    fn quickjs_enforces_capabilities_and_allows_storage_plus_player_read() {
        let cache = Arc::new(CacheStore::open_in_memory().unwrap());

        // Allowed plugin with player_read + storage + ui_toast
        let src_ok = r#"
// @id test-ok
// @name Test OK
// @version 1.0.0
// @permissions player_read, storage, ui_toast
globalThis.ytforgePlugin = {
    onVideoLookup(ctxJson) {
        const ctx = JSON.parse(ctxJson);
        const prev = Number(ytforge.storageGet("count") || "0") + 1;
        ytforge.storageSet("count", String(prev));
        ytforge.log("seen " + ctx.video_id + " #" + prev);
        ytforge.toast("Checked " + ctx.video_id);
        return "seen #" + prev + " (" + ctx.video_id + ")";
    }
};
"#;
        let h_ok = parse_plugin_header("test-ok", src_ok).unwrap();
        let out1 = run_plugin_hook(
            &h_ok,
            src_ok,
            "onVideoLookup",
            Some(r#"{"video_id":"aqz-KE-bpKQ"}"#),
            Arc::clone(&cache),
        );
        assert!(out1.ok, "unexpected err: {:?}", out1.error);
        assert_eq!(out1.note.as_deref(), Some("seen #1 (aqz-KE-bpKQ)"));
        assert_eq!(out1.toast.as_deref(), Some("Checked aqz-KE-bpKQ"));

        let out2 = run_plugin_hook(
            &h_ok,
            src_ok,
            "onVideoLookup",
            Some(r#"{"video_id":"aqz-KE-bpKQ"}"#),
            Arc::clone(&cache),
        );
        assert_eq!(out2.note.as_deref(), Some("seen #2 (aqz-KE-bpKQ)"));

        // Plugin WITHOUT http_public must NOT have ytforge.httpGet
        let src_denied = r#"
// @id test-denied
// @name Test Denied
// @version 1.0.0
globalThis.ytforgePlugin = {
    onInit() {
        return typeof ytforge.httpGet === "undefined" ? "blocked" : "leaked";
    }
};
"#;
        let h_denied = parse_plugin_header("test-denied", src_denied).unwrap();
        let out_d = run_plugin_hook(&h_denied, src_denied, "onInit", None, cache);
        assert!(out_d.ok);
        assert_eq!(out_d.note.as_deref(), Some("blocked"));
    }
}
