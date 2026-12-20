//! Hybrid hot-reloadable plugin manager (`QuickJS .js` + `wasmi .wasm`) backed by `<data_dir>/plugins/`.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Deserialize;
use ytforge_core::cache::CacheStore;
use ytforge_core::error::CoreError;
use ytforge_core::registry::validate_plugin_id;
use ytforge_core::ui_wire::PluginSummaryUi;

use crate::permissions::{parse_plugin_header, PluginHeader, ALLOWED_PERMISSIONS};
use crate::sandbox::{run_plugin_hook, PluginRunOutput};
use crate::wasm_sandbox::run_wasm_hook;

pub const SAMPLE_PLUGIN_ID: &str = "hello-video-info";
pub const SAMPLE_PLUGIN_SOURCE: &str = include_str!("../../../plugins/hello-video-info.js");

pub const SAMPLE_WASM_ID: &str = "wasm-video-counter";
pub const SAMPLE_WASM_BYTES: &[u8] = include_bytes!("../../../plugins/wasm-video-counter.wasm");
pub const SAMPLE_WASM_META: &str = include_str!("../../../plugins/wasm-video-counter.wasm.json");

#[derive(Debug, Clone, Deserialize)]
struct WasmSidecarMeta {
    id: Option<String>,
    name: Option<String>,
    version: Option<String>,
    description: Option<String>,
    #[serde(default)]
    permissions: Vec<String>,
}

#[derive(Debug, Clone)]
pub enum PluginPayload {
    QuickJs(String),
    Wasm(Vec<u8>),
}

#[derive(Debug, Clone)]
pub struct LoadedPlugin {
    pub header: PluginHeader,
    pub path: PathBuf,
    pub payload: PluginPayload,
    pub enabled: bool,
    pub last_error: Option<String>,
}

fn parse_wasm_sidecar(fallback_id: &str, json: &str) -> Result<PluginHeader, CoreError> {
    let meta: WasmSidecarMeta = serde_json::from_str(json)?;
    let id = meta.id.unwrap_or_else(|| fallback_id.to_string());
    validate_plugin_id(&id)?;
    let mut permissions = BTreeSet::new();
    for raw in meta.permissions {
        let p = raw.trim().to_ascii_lowercase();
        if p.is_empty() {
            continue;
        }
        if !ALLOWED_PERMISSIONS.contains(&p.as_str()) {
            return Err(CoreError::PermissionDenied(format!(
                "unknown permission '{p}' (allowed: {})",
                ALLOWED_PERMISSIONS.join(", ")
            )));
        }
        permissions.insert(p);
    }
    Ok(PluginHeader {
        id: id.clone(),
        name: meta.name.unwrap_or(id),
        version: meta.version.unwrap_or_else(|| "0.1.0".into()),
        description: meta
            .description
            .unwrap_or_else(|| "WebAssembly (wasmi) plugin".into()),
        permissions,
    })
}

pub struct PluginManager {
    plugins_dir: PathBuf,
    cache: Arc<CacheStore>,
    plugins: Vec<LoadedPlugin>,
}

impl PluginManager {
    pub fn new<P: AsRef<Path>>(plugins_dir: P, cache: Arc<CacheStore>) -> Self {
        Self {
            plugins_dir: plugins_dir.as_ref().to_path_buf(),
            cache,
            plugins: Vec::new(),
        }
    }

    pub fn plugins_dir(&self) -> &Path {
        &self.plugins_dir
    }

    pub fn reload(&mut self, disabled_ids: &HashSet<String>) -> Result<usize, CoreError> {
        std::fs::create_dir_all(&self.plugins_dir)
            .map_err(|e| CoreError::Storage(format!("create plugins dir: {e}")))?;
        let mut loaded = Vec::new();
        let entries = std::fs::read_dir(&self.plugins_dir)
            .map_err(|e| CoreError::Storage(format!("read plugins dir: {e}")))?;

        for entry in entries.flatten() {
            let path = entry.path();
            let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
            let fallback_id = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("plugin")
                .to_string();

            if ext == "js" {
                let source = match std::fs::read_to_string(&path) {
                    Ok(s) => s,
                    Err(_) => continue,
                };
                match parse_plugin_header(&fallback_id, &source) {
                    Ok(header) => {
                        let enabled = !disabled_ids.contains(&header.id);
                        let mut last_error = None;
                        if enabled {
                            let init = run_plugin_hook(
                                &header,
                                &source,
                                "onInit",
                                None,
                                Arc::clone(&self.cache),
                            );
                            if !init.ok {
                                last_error = init.error;
                            }
                        }
                        loaded.push(LoadedPlugin {
                            header,
                            path,
                            payload: PluginPayload::QuickJs(source),
                            enabled,
                            last_error,
                        });
                    }
                    Err(err) => {
                        loaded.push(LoadedPlugin {
                            header: PluginHeader {
                                id: fallback_id.clone(),
                                name: fallback_id,
                                version: "0.0.0".into(),
                                description: "Invalid JS plugin header".into(),
                                permissions: Default::default(),
                            },
                            path,
                            payload: PluginPayload::QuickJs(source),
                            enabled: false,
                            last_error: Some(err.to_string()),
                        });
                    }
                }
            } else if ext == "wasm" {
                let bytes = match std::fs::read(&path) {
                    Ok(b) => b,
                    Err(_) => continue,
                };
                let sidecar_path = self.plugins_dir.join(format!("{fallback_id}.wasm.json"));
                let header_res = match std::fs::read_to_string(&sidecar_path) {
                    Ok(meta_json) => parse_wasm_sidecar(&fallback_id, &meta_json),
                    Err(_) => validate_plugin_id(&fallback_id).map(|_| PluginHeader {
                        id: fallback_id.clone(),
                        name: fallback_id.clone(),
                        version: "0.1.0".into(),
                        description: "WebAssembly plugin (no sidecar manifest)".into(),
                        permissions: BTreeSet::new(),
                    }),
                };
                match header_res {
                    Ok(header) => {
                        let enabled = !disabled_ids.contains(&header.id);
                        let mut last_error = None;
                        if enabled {
                            let init = run_wasm_hook(
                                &header,
                                &bytes,
                                "onInit",
                                0,
                                0,
                                0,
                                Arc::clone(&self.cache),
                            );
                            if !init.ok {
                                last_error = init.error;
                            }
                        }
                        loaded.push(LoadedPlugin {
                            header,
                            path,
                            payload: PluginPayload::Wasm(bytes),
                            enabled,
                            last_error,
                        });
                    }
                    Err(err) => {
                        loaded.push(LoadedPlugin {
                            header: PluginHeader {
                                id: fallback_id.clone(),
                                name: fallback_id,
                                version: "0.0.0".into(),
                                description: "Invalid WASM plugin manifest".into(),
                                permissions: Default::default(),
                            },
                            path,
                            payload: PluginPayload::Wasm(bytes),
                            enabled: false,
                            last_error: Some(err.to_string()),
                        });
                    }
                }
            }
        }
        loaded.sort_by(|a, b| a.header.id.cmp(&b.header.id));
        let count = loaded.len();
        self.plugins = loaded;
        Ok(count)
    }

    pub fn install_source(
        &mut self,
        id: &str,
        source: &str,
        disabled_ids: &HashSet<String>,
    ) -> Result<PluginHeader, CoreError> {
        validate_plugin_id(id)?;
        let header = parse_plugin_header(id, source)?;
        std::fs::create_dir_all(&self.plugins_dir)
            .map_err(|e| CoreError::Storage(format!("create plugins dir: {e}")))?;
        let target = self.plugins_dir.join(format!("{}.js", header.id));
        std::fs::write(&target, source)
            .map_err(|e| CoreError::Storage(format!("write plugin file: {e}")))?;
        self.reload(disabled_ids)?;
        Ok(header)
    }

    pub fn install_wasm(
        &mut self,
        id: &str,
        wasm_bytes: &[u8],
        sidecar_json: &str,
        disabled_ids: &HashSet<String>,
    ) -> Result<PluginHeader, CoreError> {
        validate_plugin_id(id)?;
        let header = parse_wasm_sidecar(id, sidecar_json)?;
        std::fs::create_dir_all(&self.plugins_dir)
            .map_err(|e| CoreError::Storage(format!("create plugins dir: {e}")))?;
        std::fs::write(self.plugins_dir.join(format!("{}.wasm", header.id)), wasm_bytes)
            .map_err(|e| CoreError::Storage(format!("write wasm file: {e}")))?;
        std::fs::write(
            self.plugins_dir.join(format!("{}.wasm.json", header.id)),
            sidecar_json,
        )
        .map_err(|e| CoreError::Storage(format!("write wasm sidecar: {e}")))?;
        self.reload(disabled_ids)?;
        Ok(header)
    }

    pub fn install_sample(&mut self, disabled_ids: &HashSet<String>) -> Result<PluginHeader, CoreError> {
        self.install_source(SAMPLE_PLUGIN_ID, SAMPLE_PLUGIN_SOURCE, disabled_ids)
    }

    pub fn install_sample_wasm(
        &mut self,
        disabled_ids: &HashSet<String>,
    ) -> Result<PluginHeader, CoreError> {
        self.install_wasm(
            SAMPLE_WASM_ID,
            SAMPLE_WASM_BYTES,
            SAMPLE_WASM_META,
            disabled_ids,
        )
    }

    pub fn list_ui_summaries(&self) -> Vec<PluginSummaryUi> {
        self.plugins
            .iter()
            .map(|p| PluginSummaryUi {
                id: p.header.id.clone(),
                name: p.header.name.clone(),
                version: p.header.version.clone(),
                runtime: match p.payload {
                    PluginPayload::QuickJs(_) => "JS".into(),
                    PluginPayload::Wasm(_) => "WASM".into(),
                },
                description: p.header.description.clone(),
                permissions: p.header.permissions_vec(),
                enabled: p.enabled,
                error: p.last_error.clone(),
            })
            .collect()
    }

    pub fn count(&self) -> usize {
        self.plugins.len()
    }

    pub fn dispatch_video_lookup(
        &mut self,
        video_ctx_json: &str,
        likes: i32,
        dislikes: i32,
        sb_count: i32,
    ) -> Vec<PluginRunOutput> {
        let mut outs = Vec::new();
        for p in &mut self.plugins {
            if !p.enabled {
                continue;
            }
            let out = match &p.payload {
                PluginPayload::QuickJs(source) => run_plugin_hook(
                    &p.header,
                    source,
                    "onVideoLookup",
                    Some(video_ctx_json),
                    Arc::clone(&self.cache),
                ),
                PluginPayload::Wasm(bytes) => run_wasm_hook(
                    &p.header,
                    bytes,
                    "onVideoLookup",
                    likes,
                    dislikes,
                    sb_count,
                    Arc::clone(&self.cache),
                ),
            };
            p.last_error = out.error.clone();
            outs.push(out);
        }
        outs
    }
}
