//! Pure-Rust fuel-metered WebAssembly (`wasmi`) sandbox enforcing capability grants.
//! Zero JIT / W^X — safe on all Android ABIs (`arm64-v8a`, `x86_64`).

use std::sync::Arc;

use wasmi::{Caller, Config, Engine, Linker, Module, Store};
use ytforge_core::cache::CacheStore;

use crate::permissions::PluginHeader;
use crate::sandbox::PluginRunOutput;

const WASM_FUEL_BUDGET: u64 = 100_000;
const PLUGIN_STORAGE_TTL_SECS: i64 = 0;

struct WasmHostState {
    plugin_id: String,
    cache: Arc<CacheStore>,
    logs: Vec<String>,
    toast: Option<String>,
}

fn read_wasm_utf8(caller: &Caller<'_, WasmHostState>, ptr: i32, len: i32) -> Option<String> {
    if ptr < 0 || len < 0 || len > 4096 {
        return None;
    }
    let mem = caller.get_export("memory")?.into_memory()?;
    let data = mem.data(caller);
    let start = ptr as usize;
    let end = start.checked_add(len as usize)?;
    if end > data.len() {
        return None;
    }
    String::from_utf8(data[start..end].to_vec()).ok()
}

pub fn run_wasm_hook(
    header: &PluginHeader,
    wasm_bytes: &[u8],
    hook_name: &str,
    likes: i32,
    dislikes: i32,
    sb_count: i32,
    cache: Arc<CacheStore>,
) -> PluginRunOutput {
    let mut cfg = Config::default();
    cfg.consume_fuel(true);
    let engine = Engine::new(&cfg);

    let module = match Module::new(&engine, wasm_bytes) {
        Ok(m) => m,
        Err(e) => {
            return PluginRunOutput {
                plugin_id: header.id.clone(),
                ok: false,
                error: Some(format!("WASM compile error: {e}")),
                ..Default::default()
            };
        }
    };

    let mut store = Store::new(
        &engine,
        WasmHostState {
            plugin_id: header.id.clone(),
            cache,
            logs: Vec::new(),
            toast: None,
        },
    );
    if let Err(e) = store.set_fuel(WASM_FUEL_BUDGET) {
        return PluginRunOutput {
            plugin_id: header.id.clone(),
            ok: false,
            error: Some(format!("WASM fuel error: {e}")),
            ..Default::default()
        };
    }

    let mut linker = <Linker<WasmHostState>>::new(&engine);

    // Always available: ytforge.log(ptr, len)
    let _ = linker.func_wrap(
        "ytforge",
        "log",
        |mut caller: Caller<'_, WasmHostState>, ptr: i32, len: i32| {
            if let Some(msg) = read_wasm_utf8(&caller, ptr, len) {
                let state = caller.data_mut();
                if state.logs.len() < 32 {
                    state.logs.push(msg);
                }
            }
        },
    );

    // Capability: ui_toast
    if header.has("ui_toast") {
        let _ = linker.func_wrap(
            "ytforge",
            "toast",
            |mut caller: Caller<'_, WasmHostState>, ptr: i32, len: i32| {
                if let Some(msg) = read_wasm_utf8(&caller, ptr, len) {
                    caller.data_mut().toast = Some(msg);
                }
            },
        );
    }

    // Capability: storage
    if header.has("storage") {
        let _ = linker.func_wrap(
            "ytforge",
            "storage_inc",
            |caller: Caller<'_, WasmHostState>, key_ptr: i32, key_len: i32| -> i32 {
                let Some(key) = read_wasm_utf8(&caller, key_ptr, key_len) else {
                    return -1;
                };
                let state = caller.data();
                let ns = format!("plugin:{}", state.plugin_id);
                let prev: i32 = state
                    .cache
                    .get_raw_fresh(&ns, &key)
                    .ok()
                    .flatten()
                    .and_then(|s| s.parse::<i32>().ok())
                    .unwrap_or(0);
                let next = prev.saturating_add(1);
                let _ = state
                    .cache
                    .put_raw(&ns, &key, &next.to_string(), PLUGIN_STORAGE_TTL_SECS);
                next
            },
        );
    }

    let instance = match linker.instantiate_and_start(&mut store, &module) {
        Ok(i) => i,
        Err(e) => {
            return PluginRunOutput {
                plugin_id: header.id.clone(),
                ok: false,
                error: Some(format!("WASM instantiate error (check permissions): {e}")),
                ..Default::default()
            };
        }
    };

    let note = match hook_name {
        "onInit" => {
            if let Ok(f) = instance.get_typed_func::<(), i32>(&store, "on_init") {
                match f.call(&mut store, ()) {
                    Ok(code) => Some(format!("init code={code}")),
                    Err(e) => {
                        return PluginRunOutput {
                            plugin_id: header.id.clone(),
                            ok: false,
                            error: Some(format!("WASM on_init trap: {e}")),
                            logs: store.data().logs.clone(),
                            toast: store.data().toast.clone(),
                            note: None,
                        };
                    }
                }
            } else {
                None
            }
        }
        "onVideoLookup" => {
            if let Ok(f) = instance.get_typed_func::<(i32, i32, i32), i32>(&store, "on_video_lookup")
            {
                match f.call(&mut store, (likes, dislikes, sb_count)) {
                    Ok(count) => Some(format!("WASM count=#{count} (likes={likes}, sb={sb_count})")),
                    Err(e) => {
                        return PluginRunOutput {
                            plugin_id: header.id.clone(),
                            ok: false,
                            error: Some(format!("WASM on_video_lookup trap: {e}")),
                            logs: store.data().logs.clone(),
                            toast: store.data().toast.clone(),
                            note: None,
                        };
                    }
                }
            } else {
                None
            }
        }
        _ => None,
    };

    let state = store.into_data();
    PluginRunOutput {
        plugin_id: header.id.clone(),
        ok: true,
        note,
        toast: state.toast,
        logs: state.logs,
        error: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn wasmi_runs_sample_module_and_blocks_missing_permissions() {
        let wasm_bytes = include_bytes!("../../../plugins/wasm-video-counter.wasm");
        let cache = Arc::new(CacheStore::open_in_memory().unwrap());

        let mut perms = BTreeSet::new();
        perms.insert("storage".to_string());
        perms.insert("ui_toast".to_string());
        let header = PluginHeader {
            id: "wasm-video-counter".into(),
            name: "WASM Video Counter".into(),
            version: "0.2.0".into(),
            description: "test".into(),
            permissions: perms,
        };

        let init = run_wasm_hook(&header, wasm_bytes, "onInit", 0, 0, 0, Arc::clone(&cache));
        assert!(init.ok, "init failed: {:?}", init.error);
        assert_eq!(init.logs, vec!["wasm-video-counter ready"]);

        let r1 = run_wasm_hook(&header, wasm_bytes, "onVideoLookup", 100, 10, 2, Arc::clone(&cache));
        assert!(r1.ok, "r1 failed: {:?}", r1.error);
        assert_eq!(r1.note.as_deref(), Some("WASM count=#1 (likes=100, sb=2)"));

        let r2 = run_wasm_hook(&header, wasm_bytes, "onVideoLookup", 100, 10, 2, Arc::clone(&cache));
        assert_eq!(r2.note.as_deref(), Some("WASM count=#2 (likes=100, sb=2)"));

        // Missing storage + ui_toast permissions must fail linking!
        let denied_header = PluginHeader {
            id: "wasm-denied".into(),
            name: "Denied".into(),
            version: "0.2.0".into(),
            description: "test".into(),
            permissions: BTreeSet::new(),
        };
        let denied = run_wasm_hook(&denied_header, wasm_bytes, "onInit", 0, 0, 0, cache);
        assert!(!denied.ok);
    }
}
