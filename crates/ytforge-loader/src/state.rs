//! Global runtime state for `libytforge.so`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use serde::Serialize;
use tokio::runtime::Runtime;
use ytforge_core::cache::{CachePerfStats, CacheStore, IndexStats, VideoIndexEntry, VideoSearchHit};
use ytforge_core::config::{AppConfig, UserSettings, YTFORGE_VERSION};
use ytforge_core::fetcher::{FetcherMetrics, UnifiedFetcher};
use ytforge_core::integrations::dearrow::DeArrowBranding;
use ytforge_core::integrations::ryd::RydVotes;
use ytforge_core::integrations::sponsorblock::SponsorSegment;
use ytforge_core::pipeline::EnrichedVideo;
use ytforge_core::proxy::{LoopbackProxy, ProxyStats};
use ytforge_core::registry::{
    compatible_entries, download_verified_plugin, download_verified_plugin_bytes,
    fetch_registry_index,
};
use ytforge_core::streams::{
    sanitize_file_name, validate_http_url, DownloadProgress, StreamEngine, StreamReport,
    DEFAULT_DOWNLOAD_CONNECTIONS,
};
use ytforge_core::ui_wire::{
    build_inspector_screen_full, build_plugins_screen, build_settings_screen_full,
    normalize_lang_pref, resolve_lang, UiActionResult, UiScreen,
};
use ytforge_runtime::manager::PluginManager;

static STATE: OnceLock<YtForgeState> = OnceLock::new();

#[derive(Debug, Clone, Serialize)]
pub struct LookupBundle {
    pub video_id: String,
    pub cache_hits: Vec<String>,
    pub dearrow: Option<DeArrowBranding>,
    pub ryd: Option<RydVotes>,
    pub sponsorblock: Vec<SponsorSegment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filter_tags: Vec<String>,
    pub plugin_notes: Vec<String>,
    pub toast: Option<String>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BatchLookupBundle {
    pub items: Vec<LookupBundle>,
    pub deduplicated_count: usize,
    pub cache_hit_videos: usize,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchIndexResponse {
    pub hits: Vec<VideoSearchHit>,
    pub fts_enabled: bool,
    pub indexed_videos: u64,
    pub with_transcripts: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PerfSnapshot {
    pub version: String,
    pub abi: String,
    pub host_version: String,
    pub cache: CachePerfStats,
    pub fetcher: FetcherMetrics,
    pub proxy: ProxyStats,
}

struct MutableState {
    settings: UserSettings,
    device_lang: String,
    plugins: PluginManager,
    last_status: String,
    last_video_id: String,
    has_lookup: bool,
    last_summary_title: String,
    last_summary_body: String,
    last_summary_badge: String,
    last_search_query: String,
    last_search_body: String,
    last_stream_url: String,
    last_stream_summary: String,
    last_stream_badge: String,
}

pub struct YtForgeState {
    settings_path: PathBuf,
    downloads_dir: PathBuf,
    abi: String,
    host_version: String,
    rt: Runtime,
    cache: Arc<CacheStore>,
    fetcher: UnifiedFetcher,
    streams: StreamEngine,
    proxy: LoopbackProxy,
    inner: Mutex<MutableState>,
}

pub fn extract_video_id(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    // Check common YouTube URL forms
    if let Some(pos) = trimmed.find("v=") {
        let rest = &trimmed[pos + 2..];
        let id: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
        if !id.is_empty() {
            return id;
        }
    }
    for marker in ["youtu.be/", "/shorts/", "/live/", "/embed/"] {
        if let Some(pos) = trimmed.find(marker) {
            let rest = &trimmed[pos + marker.len()..];
            let id: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
            if !id.is_empty() {
                return id;
            }
        }
    }
    trimmed.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect()
}

fn load_settings(path: &Path) -> UserSettings {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_settings(path: &Path, settings: &UserSettings) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(settings) {
        let _ = std::fs::write(path, json);
    }
}

pub fn init_global(data_dir: &str, abi: &str, host_version: &str) -> Result<&'static YtForgeState, String> {
    if let Some(existing) = STATE.get() {
        return Ok(existing);
    }
    let state = YtForgeState::new(PathBuf::from(data_dir), abi.to_string(), host_version.to_string())?;
    let _ = STATE.set(state);
    Ok(STATE.get().expect("state initialized"))
}

pub fn get_global() -> Option<&'static YtForgeState> {
    STATE.get()
}

impl YtForgeState {
    pub fn new(base_dir: PathBuf, abi: String, host_version: String) -> Result<Self, String> {
        let _ = std::fs::create_dir_all(&base_dir);
        let settings_path = base_dir.join("settings.json");
        let cache_path = base_dir.join("cache.sqlite");
        let plugins_dir = base_dir.join("plugins");
        let downloads_dir = base_dir.join("downloads");
        let _ = std::fs::create_dir_all(&downloads_dir);

        let cache = Arc::new(CacheStore::open(&cache_path).map_err(|e| format!("sqlite open: {e}"))?);
        let cfg = AppConfig::default();
        let fetcher = UnifiedFetcher::new(cfg.clone(), Arc::clone(&cache)).map_err(|e| e.to_string())?;
        let streams = StreamEngine::new(cfg.http_timeout_ms.max(30_000), cfg.connect_timeout_ms)
            .map_err(|e| e.to_string())?;
        let proxy = LoopbackProxy::new().map_err(|e| format!("proxy init: {e}"))?;
        let rt = Runtime::new().map_err(|e| format!("tokio init: {e}"))?;

        let settings = load_settings(&settings_path);
        let disabled: HashSet<String> = settings.disabled_plugins.iter().cloned().collect();
        let mut plugins = PluginManager::new(plugins_dir, Arc::clone(&cache));
        let count = plugins.reload(&disabled).unwrap_or(0);

        let mut last_status = format!("Loaded cleanly ({count} plugin(s))");
        if settings.loopback_proxy_enabled {
            match proxy.start_with_handle(rt.handle().clone()) {
                Ok(port) => {
                    last_status = format!("{last_status} • proxy 127.0.0.1:{port}");
                }
                Err(e) => {
                    last_status = format!("{last_status} • proxy failed: {e}");
                }
            }
        }

        Ok(Self {
            settings_path,
            downloads_dir,
            abi,
            host_version,
            rt,
            cache,
            fetcher,
            streams,
            proxy,
            inner: Mutex::new(MutableState {
                settings,
                device_lang: "en".into(),
                plugins,
                last_status,
                last_video_id: "aqz-KE-bpKQ".into(),
                has_lookup: false,
                last_summary_title: "No lookup run yet".into(),
                last_summary_body: "Tap Inspect or Quick Test to fetch DeArrow, RYD, SponsorBlock, and run QuickJS + wasmi plugins.".into(),
                last_summary_badge: "IDLE".into(),
                last_search_query: String::new(),
                last_search_body: String::new(),
                last_stream_url: String::new(),
                last_stream_summary: String::new(),
                last_stream_badge: String::new(),
            }),
        })
    }

    pub fn set_device_language(&self, lang_tag: &str) {
        let normalized = if lang_tag.trim().to_ascii_lowercase().starts_with("th") {
            "th"
        } else {
            "en"
        };
        if let Ok(mut g) = self.inner.lock() {
            g.device_lang = normalized.into();
        }
    }

    pub fn is_floating_pill_enabled(&self) -> bool {
        self.inner
            .lock()
            .map(|g| g.settings.floating_pill_enabled)
            .unwrap_or(false)
    }

    pub fn get_perf_snapshot(&self) -> PerfSnapshot {
        PerfSnapshot {
            version: YTFORGE_VERSION.to_string(),
            abi: self.abi.clone(),
            host_version: self.host_version.clone(),
            cache: self.cache.perf_stats(),
            fetcher: self.fetcher.metrics(),
            proxy: self.proxy.stats(),
        }
    }

    pub fn toggle_proxy(&self, enabled: bool) -> ProxyStats {
        let proxy_result = if enabled {
            self.proxy.start_with_handle(self.rt.handle().clone())
        } else {
            self.proxy.stop();
            Ok(0)
        };
        let stats = self.proxy.stats();
        if let Ok(mut g) = self.inner.lock() {
            g.settings.loopback_proxy_enabled = enabled;
            save_settings(&self.settings_path, &g.settings);
            g.last_status = match proxy_result {
                Ok(port) if enabled => format!("Loopback Proxy ON (127.0.0.1:{port})"),
                Ok(_) => "Loopback Proxy OFF".into(),
                Err(e) => format!("Loopback Proxy error: {e}"),
            };
        }
        stats
    }

    pub fn render_screen(&self, screen_id: &str) -> UiScreen {
        let stats = self.cache.stats().unwrap_or(ytforge_core::cache::CacheStats {
            total_entries: 0,
            fresh_entries: 0,
            namespaces: vec![],
        });
        let cache_perf = self.cache.perf_stats();
        let fetcher_metrics = self.fetcher.metrics();
        let proxy_stats = self.proxy.stats();
        let guard = match self.inner.lock() {
            Ok(g) => g,
            Err(_) => {
                return build_settings_screen_full(
                    &UserSettings::default(),
                    &stats,
                    &cache_perf,
                    &fetcher_metrics,
                    &proxy_stats,
                    0,
                    "state lock poisoned",
                    &self.abi,
                    &self.host_version,
                    "en",
                );
            }
        };
        let lang = resolve_lang(&guard.settings.language, &guard.device_lang);
        let th = lang == "th";
        match screen_id {
            "plugins" if guard.settings.developer_mode => build_plugins_screen(
                &guard.settings,
                &guard.plugins.list_ui_summaries(),
                &guard.last_status,
                &guard.device_lang,
            ),
            "inspector" => {
                let (title, body, badge) = if !guard.has_lookup {
                    if guard.settings.developer_mode {
                        if th {
                            (
                                "ยังไม่มีผลการตรวจสอบ",
                                "แตะตรวจสอบ หรือทดสอบด่วน เพื่อดึง DeArrow, RYD, SponsorBlock และรันปลั๊กอิน QuickJS + wasmi",
                                "IDLE",
                            )
                        } else {
                            (
                                guard.last_summary_title.as_str(),
                                guard.last_summary_body.as_str(),
                                guard.last_summary_badge.as_str(),
                            )
                        }
                    } else if th {
                        (
                            "ยังไม่มีข้อมูลคลิป",
                            "ใส่รหัสหรือลิงก์วิดีโอแล้วแตะตรวจสอบเพื่อดูรายละเอียด",
                            "พร้อมใช้งาน",
                        )
                    } else {
                        (
                            "No video checked yet",
                            "Enter a YouTube video ID or link and tap Check to see details.",
                            "READY",
                        )
                    }
                } else {
                    (
                        guard.last_summary_title.as_str(),
                        guard.last_summary_body.as_str(),
                        guard.last_summary_badge.as_str(),
                    )
                };
                let idx_stats = self.cache.index_stats().unwrap_or_default();
                let dl = self.streams.status();
                let dl_status = format_download_status(&dl, th);
                let can_export = dl.state == "completed" && !dl.file_path.is_empty();
                build_inspector_screen_full(
                    &guard.settings,
                    &guard.last_video_id,
                    title,
                    body,
                    badge,
                    &guard.last_search_query,
                    &guard.last_search_body,
                    &idx_stats,
                    &guard.last_stream_url,
                    &guard.last_stream_summary,
                    &guard.last_stream_badge,
                    &dl_status,
                    can_export,
                    &guard.device_lang,
                )
            }
            _ => build_settings_screen_full(
                &guard.settings,
                &stats,
                &cache_perf,
                &fetcher_metrics,
                &proxy_stats,
                guard.plugins.count(),
                &guard.last_status,
                &self.abi,
                &self.host_version,
                &guard.device_lang,
            ),
        }
    }

    fn enrich_to_lookup_bundle(&self, enriched: EnrichedVideo) -> LookupBundle {
        let mut bundle = LookupBundle {
            video_id: enriched.video_id,
            cache_hits: enriched.cache_hits,
            dearrow: enriched.dearrow,
            ryd: enriched.ryd,
            sponsorblock: enriched.sponsorblock,
            filter_tags: enriched.filter_tags,
            plugin_notes: Vec::new(),
            toast: None,
            errors: enriched.errors,
        };

        // Hybrid plugin hooks (QuickJS .js + wasmi .wasm)
        if let Ok(ctx_json) = serde_json::to_string(&bundle) {
            let likes = bundle
                .ryd
                .as_ref()
                .map(|r| r.likes.min(i32::MAX as u64) as i32)
                .unwrap_or(0);
            let dislikes = bundle
                .ryd
                .as_ref()
                .map(|r| r.dislikes.min(i32::MAX as u64) as i32)
                .unwrap_or(0);
            let sb_count = bundle.sponsorblock.len().min(i32::MAX as usize) as i32;
            if let Ok(mut guard) = self.inner.lock() {
                let outs = guard
                    .plugins
                    .dispatch_video_lookup(&ctx_json, likes, dislikes, sb_count);
                for o in outs {
                    if let Some(note) = o.note {
                        bundle.plugin_notes.push(format!("[{}] {note}", o.plugin_id));
                    }
                    if let Some(err) = o.error {
                        bundle.errors.push(format!("Plugin {}: {err}", o.plugin_id));
                    }
                    if bundle.toast.is_none() && o.toast.is_some() {
                        bundle.toast = o.toast;
                    }
                }
            }
        }
        // Auto-index enriched metadata into SQLite FTS5 (preserving existing title/channel/transcript).
        if !bundle.video_id.is_empty() {
            if let Ok(g) = self.inner.lock() {
                let da_title = bundle
                    .dearrow
                    .as_ref()
                    .and_then(|d| d.title.clone())
                    .unwrap_or_default();
                let entry = VideoIndexEntry {
                    video_id: bundle.video_id.clone(),
                    original_title: String::new(),
                    dearrow_title: da_title,
                    channel: String::new(),
                    transcript: String::new(),
                };
                let _ = self.cache.upsert_video_index(
                    &entry,
                    g.settings.fts_max_entries,
                    g.settings.fts_retention_days,
                );
            }
        }
        bundle
    }

    pub fn search_index(&self, query: &str, limit: usize) -> SearchIndexResponse {
        let stats: IndexStats = self.cache.index_stats().unwrap_or_default();
        let hits = self.cache.search_videos(query, limit).unwrap_or_default();
        SearchIndexResponse {
            hits,
            fts_enabled: stats.fts_enabled,
            indexed_videos: stats.indexed_videos,
            with_transcripts: stats.with_transcripts,
        }
    }

    pub fn index_video_metadata(&self, raw_json: &str) -> bool {
        let Ok(entry) = serde_json::from_str::<VideoIndexEntry>(raw_json) else {
            return false;
        };
        let (max_entries, retention_days) = self
            .inner
            .lock()
            .map(|g| (g.settings.fts_max_entries, g.settings.fts_retention_days))
            .unwrap_or((500, 90));
        self.cache
            .upsert_video_index(&entry, max_entries, retention_days)
            .is_ok()
    }

    pub fn lookup_video(&self, raw_input: &str) -> LookupBundle {
        let video_id = extract_video_id(raw_input);
        let settings = self
            .inner
            .lock()
            .map(|g| g.settings.clone())
            .unwrap_or_default();

        if video_id.is_empty() {
            return LookupBundle {
                video_id: String::new(),
                cache_hits: Vec::new(),
                dearrow: None,
                ryd: None,
                sponsorblock: Vec::new(),
                filter_tags: Vec::new(),
                plugin_notes: Vec::new(),
                toast: None,
                errors: vec!["Video ID is empty".into()],
            };
        }

        let enriched = self.rt.block_on(self.fetcher.enrich_one(&video_id, &settings));
        let bundle = self.enrich_to_lookup_bundle(enriched);

        // Update inspector summary
        let mut lines = Vec::new();
        if let Some(da) = &bundle.dearrow {
            if let Some(t) = &da.title {
                lines.push(format!("DeArrow Title: {t}"));
            } else if da.original_title_kept {
                lines.push("DeArrow: Original title kept".into());
            }
            if da.thumbnail_url.is_some() {
                lines.push("DeArrow Thumbnail: available".into());
            }
        } else if settings.dearrow_enabled {
            lines.push("DeArrow: no community entry".into());
        }
        if let Some(r) = &bundle.ryd {
            lines.push(format!(
                "RYD: {} likes / {} dislikes ({:.1}% like)",
                r.likes,
                r.dislikes,
                r.like_ratio * 100.0
            ));
        }
        if settings.sponsorblock_enabled {
            lines.push(format!("SponsorBlock: {} segment(s)", bundle.sponsorblock.len()));
            for s in bundle.sponsorblock.iter().take(5) {
                lines.push(format!(
                    "  • {} [{}] {:.1}s – {:.1}s",
                    s.category,
                    s.action_type,
                    s.start_ms as f64 / 1000.0,
                    s.end_ms as f64 / 1000.0
                ));
            }
        }
        if !bundle.plugin_notes.is_empty() {
            lines.push("Hybrid Plugins:".into());
            for n in &bundle.plugin_notes {
                lines.push(format!("  • {n}"));
            }
        }
        if !bundle.cache_hits.is_empty() {
            lines.push(format!("SQLite Cache Hits: {}", bundle.cache_hits.join(", ")));
        }
        if !bundle.errors.is_empty() {
            lines.push(format!("Warnings: {}", bundle.errors.join(" | ")));
        }

        let badge = if !bundle.cache_hits.is_empty() {
            "CACHE HIT"
        } else if bundle.errors.is_empty() {
            "LIVE OK"
        } else {
            "PARTIAL"
        };

        if let Ok(mut guard) = self.inner.lock() {
            guard.last_video_id = video_id.clone();
            guard.has_lookup = true;
            guard.last_summary_title = format!("Video: {video_id}");
            guard.last_summary_body = lines.join("\n");
            guard.last_summary_badge = badge.into();
            guard.last_status = format!("Inspected {video_id} ({badge})");
        }

        bundle
    }

    /// Coarse-grained batched lookup accepting a JSON array of video IDs/URLs
    /// (or comma/newline-separated string fallback).
    pub fn lookup_videos_batch(&self, raw_ids_json: &str) -> BatchLookupBundle {
        let trimmed = raw_ids_json.trim();
        if trimmed.is_empty() {
            return BatchLookupBundle {
                items: Vec::new(),
                deduplicated_count: 0,
                cache_hit_videos: 0,
                errors: Vec::new(),
            };
        }

        let raw_list: Vec<String> = serde_json::from_str::<Vec<String>>(trimmed).unwrap_or_else(|_| {
            trimmed
                .split(|c| c == ',' || c == '\n' || c == ';')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        });

        let video_ids: Vec<String> = raw_list
            .iter()
            .map(|s| extract_video_id(s))
            .filter(|id| !id.is_empty())
            .collect();

        let settings = self
            .inner
            .lock()
            .map(|g| g.settings.clone())
            .unwrap_or_default();

        let batch = self.rt.block_on(self.fetcher.enrich_batch(&video_ids, &settings));
        let items: Vec<LookupBundle> = batch
            .items
            .into_iter()
            .map(|e| self.enrich_to_lookup_bundle(e))
            .collect();

        BatchLookupBundle {
            items,
            deduplicated_count: batch.deduplicated_count,
            cache_hit_videos: batch.cache_hit_videos,
            errors: Vec::new(),
        }
    }

    pub fn inspect_streams(&self, input: &str, optional_player_json: Option<&str>) -> StreamReport {
        self.rt
            .block_on(self.streams.inspect(input, optional_player_json))
    }

    pub fn start_stream_download(
        &self,
        url: &str,
        file_name: &str,
        connections: usize,
    ) -> DownloadProgress {
        let valid_url = match validate_http_url(url) {
            Ok(u) => u,
            Err(e) => {
                return DownloadProgress {
                    state: "failed".into(),
                    url: url.trim().to_string(),
                    error: e.to_string(),
                    ..Default::default()
                };
            }
        };
        let fallback_name = valid_url
            .rsplit('/')
            .next()
            .unwrap_or("ytforge_media.mp4");
        let safe_name = sanitize_file_name(
            if file_name.trim().is_empty() {
                fallback_name
            } else {
                file_name
            },
            "ytforge_media.mp4",
        );
        let dest_path = self.downloads_dir.join(&safe_name);
        let engine = self.streams.clone();
        let u = valid_url.clone();
        let conns = connections.clamp(1, 4);
        let _ = self.rt.spawn(async move {
            let _ = engine.download_to_file(&u, &dest_path, conns).await;
        });
        DownloadProgress {
            state: "downloading".into(),
            url: valid_url,
            file_path: self.downloads_dir.join(&safe_name).to_string_lossy().to_string(),
            file_name: safe_name,
            connections: conns,
            ..Default::default()
        }
    }

    pub fn download_status(&self) -> DownloadProgress {
        self.streams.status()
    }

    pub fn cancel_download(&self) -> bool {
        self.streams.cancel()
    }

    pub fn invoke_action(&self, screen_id: &str, action_id: &str, value: &str) -> UiActionResult {
        let mut toast: Option<String> = None;
        let mut export_file_path: Option<String> = None;
        let mut export_file_name: Option<String> = None;
        let mut target_screen = screen_id.to_string();
        let mut ok = true;
        let message: String;

        let (dev_mode, lang) = self
            .inner
            .lock()
            .map(|g| (g.settings.developer_mode, resolve_lang(&g.settings.language, &g.device_lang)))
            .unwrap_or((false, "en"));
        let th = lang == "th";

        match action_id {
            "switch_tab" => {
                target_screen = value.to_string();
                message = format!("Switched to {target_screen}");
            }
            "back_to_settings" => {
                target_screen = "settings".into();
                message = "Back to settings".into();
            }
            "toggle_dearrow" => {
                if let Ok(mut g) = self.inner.lock() {
                    g.settings.dearrow_enabled = value == "true";
                    save_settings(&self.settings_path, &g.settings);
                    g.last_status = format!("DeArrow {}", if g.settings.dearrow_enabled { "ON" } else { "OFF" });
                }
                message = "Updated DeArrow".into();
            }
            "toggle_ryd" => {
                if let Ok(mut g) = self.inner.lock() {
                    g.settings.ryd_enabled = value == "true";
                    save_settings(&self.settings_path, &g.settings);
                    g.last_status = format!("RYD {}", if g.settings.ryd_enabled { "ON" } else { "OFF" });
                }
                message = "Updated RYD".into();
            }
            "toggle_sponsorblock" => {
                if let Ok(mut g) = self.inner.lock() {
                    g.settings.sponsorblock_enabled = value == "true";
                    save_settings(&self.settings_path, &g.settings);
                    g.last_status = format!(
                        "SponsorBlock {}",
                        if g.settings.sponsorblock_enabled { "ON" } else { "OFF" }
                    );
                }
                message = "Updated SponsorBlock".into();
            }
            "toggle_filter_pipeline" => {
                let enabled = value == "true";
                if let Ok(mut g) = self.inner.lock() {
                    g.settings.filter_pipeline_enabled = enabled;
                    save_settings(&self.settings_path, &g.settings);
                    g.last_status = format!(
                        "Filter Pipeline {}",
                        if enabled { "ON" } else { "OFF" }
                    );
                }
                message = "Updated Filter Pipeline".into();
            }
            "toggle_loopback_proxy" => {
                let enabled = value == "true";
                let stats = self.toggle_proxy(enabled);
                if enabled && !stats.running {
                    ok = false;
                    let err_txt = stats.last_error.unwrap_or_else(|| "bind failed".into());
                    message = if th {
                        format!("เปิด Loopback Proxy ไม่สำเร็จ: {err_txt}")
                    } else {
                        format!("Failed to start Loopback Proxy: {err_txt}")
                    };
                } else if enabled {
                    message = if th {
                        format!("เปิด Loopback Proxy แล้ว (127.0.0.1:{})", stats.port)
                    } else {
                        format!("Loopback Proxy ON (127.0.0.1:{})", stats.port)
                    };
                } else {
                    message = if th {
                        "ปิด Loopback Proxy แล้ว".into()
                    } else {
                        "Loopback Proxy OFF".into()
                    };
                }
                toast = Some(message.clone());
            }
            "optimize_cache" => {
                match self.cache.optimize() {
                    Ok(()) => {
                        let msg = if th {
                            "ปรับแต่ง SQLite ด้วย PRAGMA optimize แล้ว".to_string()
                        } else {
                            "Optimized SQLite (PRAGMA optimize)".to_string()
                        };
                        if let Ok(mut g) = self.inner.lock() {
                            g.last_status = msg.clone();
                        }
                        toast = Some(msg.clone());
                        message = msg;
                    }
                    Err(e) => {
                        ok = false;
                        let msg = format!("Optimize SQLite failed: {e}");
                        if let Ok(mut g) = self.inner.lock() {
                            g.last_status = msg.clone();
                        }
                        toast = Some(msg.clone());
                        message = msg;
                    }
                }
            }
            "toggle_floating_pill" => {
                let enabled = value == "true";
                if let Ok(mut g) = self.inner.lock() {
                    g.settings.floating_pill_enabled = enabled;
                    save_settings(&self.settings_path, &g.settings);
                    g.last_status = format!(
                        "Floating Pill {}",
                        if enabled { "ON" } else { "OFF" }
                    );
                }
                toast = Some(if th {
                    if enabled {
                        "เปิดปุ่มลัดลอยบนหน้าจอแล้ว".into()
                    } else {
                        "ซ่อนปุ่มลัดลอยแล้ว".into()
                    }
                } else if enabled {
                    "Floating Quick Button enabled".into()
                } else {
                    "Floating Quick Button hidden".into()
                });
                message = "Updated Floating Pill".into();
            }
            "toggle_developer_mode" => {
                let enabled = value == "true";
                let mut new_th = th;
                if let Ok(mut g) = self.inner.lock() {
                    g.settings.developer_mode = enabled;
                    save_settings(&self.settings_path, &g.settings);
                    g.last_status = format!(
                        "Developer Mode {}",
                        if enabled { "ON" } else { "OFF" }
                    );
                    new_th = resolve_lang(&g.settings.language, &g.device_lang) == "th";
                }
                if !enabled && (target_screen == "plugins" || target_screen == "inspector") {
                    target_screen = "settings".into();
                }
                toast = Some(if new_th {
                    if enabled {
                        "เปิดโหมดนักพัฒนาแล้ว".into()
                    } else {
                        "กลับสู่โหมดทั่วไปแล้ว".into()
                    }
                } else if enabled {
                    "Developer Mode enabled".into()
                } else {
                    "Switched to Simple Mode".into()
                });
                message = "Updated Developer Mode".into();
            }
            "set_language" => {
                let pref = normalize_lang_pref(value);
                let resolved = if let Ok(mut g) = self.inner.lock() {
                    g.settings.language = pref.into();
                    save_settings(&self.settings_path, &g.settings);
                    let res = resolve_lang(&g.settings.language, &g.device_lang);
                    g.last_status = format!("Language: {pref} ({res})");
                    res
                } else {
                    "en"
                };
                toast = Some(match (pref, resolved) {
                    ("th", _) => "เปลี่ยนภาษาเป็นภาษาไทยแล้ว".into(),
                    ("en", _) => "Language set to English".into(),
                    (_, "th") => "ใช้ภาษาตามระบบ (ไทย)".into(),
                    _ => "Following system language (English)".into(),
                });
                message = format!("Language set to {pref}");
            }
            "clear_cache" => {
                let removed = self.cache.clear_all().unwrap_or(0);
                if let Ok(mut g) = self.inner.lock() {
                    g.last_status = format!("Cleared {removed} cached row(s)");
                }
                let msg = if dev_mode {
                    if th {
                        format!("ล้างแคช SQLite {removed} รายการแล้ว")
                    } else {
                        format!("Cleared {removed} cached entries")
                    }
                } else if th {
                    format!("ล้างข้อมูลที่บันทึกไว้ {removed} รายการแล้ว")
                } else if removed == 1 {
                    "Cleared 1 saved item".into()
                } else {
                    format!("Cleared {removed} saved items")
                };
                toast = Some(msg.clone());
                message = msg;
            }
            "reload_plugins" => {
                if let Ok(mut g) = self.inner.lock() {
                    let disabled: HashSet<String> =
                        g.settings.disabled_plugins.iter().cloned().collect();
                    match g.plugins.reload(&disabled) {
                        Ok(n) => {
                            g.last_status = format!("Reloaded {n} QuickJS plugin(s)");
                            toast = Some(format!("Reloaded {n} plugin(s)"));
                            message = g.last_status.clone();
                        }
                        Err(e) => {
                            ok = false;
                            g.last_status = format!("Reload error: {e}");
                            message = g.last_status.clone();
                        }
                    }
                } else {
                    ok = false;
                    message = "Lock error".into();
                }
            }
            "install_sample_plugin" => {
                if let Ok(mut g) = self.inner.lock() {
                    let disabled: HashSet<String> =
                        g.settings.disabled_plugins.iter().cloned().collect();
                    match g.plugins.install_sample(&disabled) {
                        Ok(h) => {
                            g.last_status = format!("Installed [JS] {} v{}", h.id, h.version);
                            toast = Some(format!("Installed {}", h.name));
                            message = g.last_status.clone();
                        }
                        Err(e) => {
                            ok = false;
                            g.last_status = format!("Sample JS install failed: {e}");
                            message = g.last_status.clone();
                        }
                    }
                } else {
                    ok = false;
                    message = "Lock error".into();
                }
            }
            "install_sample_wasm_plugin" => {
                if let Ok(mut g) = self.inner.lock() {
                    let disabled: HashSet<String> =
                        g.settings.disabled_plugins.iter().cloned().collect();
                    match g.plugins.install_sample_wasm(&disabled) {
                        Ok(h) => {
                            g.last_status = format!("Installed [WASM] {} v{}", h.id, h.version);
                            toast = Some(format!("Installed {}", h.name));
                            message = g.last_status.clone();
                        }
                        Err(e) => {
                            ok = false;
                            g.last_status = format!("Sample WASM install failed: {e}");
                            message = g.last_status.clone();
                        }
                    }
                } else {
                    ok = false;
                    message = "Lock error".into();
                }
            }
            "sync_registry" => {
                let url = value.trim().to_string();
                if let Ok(mut g) = self.inner.lock() {
                    g.settings.registry_url = url.clone();
                    save_settings(&self.settings_path, &g.settings);
                }
                match self.rt.block_on(fetch_registry_index(&url)) {
                    Ok(index) => {
                        let compat = compatible_entries(&index);
                        let mut installed = 0usize;
                        let mut failed = Vec::new();
                        for entry in compat {
                            let is_wasm = entry.runtime.eq_ignore_ascii_case("wasm");
                            if is_wasm {
                                match self.rt.block_on(download_verified_plugin_bytes(entry)) {
                                    Ok(bytes) => {
                                        let sidecar = serde_json::json!({
                                            "id": entry.id,
                                            "name": entry.name,
                                            "version": entry.version,
                                            "description": entry.description,
                                            "permissions": entry.permissions,
                                        })
                                        .to_string();
                                        if let Ok(mut g) = self.inner.lock() {
                                            let disabled: HashSet<String> =
                                                g.settings.disabled_plugins.iter().cloned().collect();
                                            if g.plugins
                                                .install_wasm(&entry.id, &bytes, &sidecar, &disabled)
                                                .is_ok()
                                            {
                                                installed += 1;
                                            }
                                        }
                                    }
                                    Err(e) => failed.push(format!("{}: {e}", entry.id)),
                                }
                            } else {
                                match self.rt.block_on(download_verified_plugin(entry)) {
                                    Ok(src) => {
                                        if let Ok(mut g) = self.inner.lock() {
                                            let disabled: HashSet<String> =
                                                g.settings.disabled_plugins.iter().cloned().collect();
                                            if g.plugins
                                                .install_source(&entry.id, &src, &disabled)
                                                .is_ok()
                                            {
                                                installed += 1;
                                            }
                                        }
                                    }
                                    Err(e) => failed.push(format!("{}: {e}", entry.id)),
                                }
                            }
                        }
                        let msg = if failed.is_empty() {
                            format!("Synced {installed} verified plugin(s)")
                        } else {
                            format!("Synced {installed}, failed: {}", failed.join("; "))
                        };
                        if let Ok(mut g) = self.inner.lock() {
                            g.last_status = msg.clone();
                        }
                        toast = Some(msg.clone());
                        message = msg;
                    }
                    Err(e) => {
                        ok = false;
                        let msg = format!("Registry sync failed: {e}");
                        if let Ok(mut g) = self.inner.lock() {
                            g.last_status = msg.clone();
                        }
                        message = msg;
                    }
                }
            }
            "lookup_video" | "lookup_sample" => {
                target_screen = "inspector".into();
                let target = if action_id == "lookup_sample" {
                    "aqz-KE-bpKQ"
                } else {
                    value
                };
                let bundle = self.lookup_video(target);
                toast = bundle.toast.clone();
                message = format!("Inspected {}", bundle.video_id);
            }
            "search_index" => {
                target_screen = "inspector".into();
                let res = self.search_index(value, 15);
                let body = if res.hits.is_empty() {
                    if th {
                        "ไม่พบคลิปที่ตรงกับคำค้นหา".into()
                    } else {
                        "No saved videos match that query.".into()
                    }
                } else {
                    res.hits
                        .iter()
                        .map(|h| {
                            let title = if !h.dearrow_title.is_empty() {
                                h.dearrow_title.as_str()
                            } else if !h.original_title.is_empty() {
                                h.original_title.as_str()
                            } else {
                                h.video_id.as_str()
                            };
                            let mut line = format!("• {} ({})", title, h.video_id);
                            if !h.channel.is_empty() {
                                line.push_str(&format!(" — {}", h.channel));
                            }
                            if !h.snippet.is_empty() {
                                line.push_str(&format!("\n  {}", h.snippet));
                            }
                            line
                        })
                        .collect::<Vec<_>>()
                        .join("\n")
                };
                if let Ok(mut g) = self.inner.lock() {
                    g.last_search_query = value.trim().to_string();
                    g.last_search_body = body;
                    g.last_status = format!("Search found {} result(s)", res.hits.len());
                }
                message = format!("Found {} match(es)", res.hits.len());
            }
            "clear_history" => {
                target_screen = "inspector".into();
                let removed = self.cache.clear_index().unwrap_or(0);
                if let Ok(mut g) = self.inner.lock() {
                    g.last_search_query.clear();
                    g.last_search_body.clear();
                    g.last_status = format!("Cleared {removed} indexed video(s)");
                }
                let msg = if th {
                    format!("ล้างดัชนีค้นหา {removed} รายการแล้ว")
                } else {
                    format!("Cleared {removed} indexed video(s)")
                };
                toast = Some(msg.clone());
                message = msg;
            }
            "inspect_streams" => {
                target_screen = "inspector".into();
                let raw = value.trim().to_string();
                let report = self.inspect_streams(&raw, None);
                let mut lines = Vec::new();
                if !report.title.is_empty() {
                    lines.push(format!("{} — {}", report.title, report.author));
                }
                for (i, s) in report.streams.iter().take(6).enumerate() {
                    let size_txt = s
                        .content_length
                        .map(|b| format!("{:.2} MiB", b as f64 / (1024.0 * 1024.0)))
                        .unwrap_or_else(|| "unknown size".into());
                    let range_txt = if s.supports_range { "Range OK" } else { "Single" };
                    let q = if s.quality_label.is_empty() {
                        s.container.as_str()
                    } else {
                        s.quality_label.as_str()
                    };
                    lines.push(format!(
                        "{}. {} {} • {} • {}",
                        i + 1,
                        q,
                        s.container,
                        size_txt,
                        range_txt
                    ));
                }
                for w in &report.warnings {
                    lines.push(format!("Note: {w}"));
                }
                let badge = if !report.streams.is_empty() {
                    format!("{} STREAM(S)", report.streams.len())
                } else if !report.title.is_empty() {
                    "OEMBED".into()
                } else {
                    "EMPTY".into()
                };
                let preferred_url = report
                    .streams
                    .first()
                    .map(|s| s.url.clone())
                    .unwrap_or_else(|| raw.clone());
                if let Ok(mut g) = self.inner.lock() {
                    g.last_stream_url = preferred_url;
                    g.last_stream_summary = lines.join("\n");
                    g.last_stream_badge = badge;
                    g.last_status = format!("Inspected streams ({})", report.streams.len());
                }
                message = format!("Found {} stream(s)", report.streams.len());
            }
            "download_stream" => {
                target_screen = "inspector".into();
                let url = if !value.trim().is_empty() {
                    value.trim().to_string()
                } else {
                    self.inner
                        .lock()
                        .map(|g| g.last_stream_url.clone())
                        .unwrap_or_default()
                };
                if url.is_empty() {
                    ok = false;
                    message = if th {
                        "กรุณาวางลิงก์ไฟล์ก่อนดาวน์โหลด".into()
                    } else {
                        "Enter a direct media link first".into()
                    };
                    toast = Some(message.clone());
                } else {
                    let prog = self.start_stream_download(&url, "", DEFAULT_DOWNLOAD_CONNECTIONS);
                    if prog.state == "failed" {
                        ok = false;
                        message = prog.error.clone();
                    } else {
                        message = if th {
                            format!("เริ่มดาวน์โหลด {} แล้ว", prog.file_name)
                        } else {
                            format!("Downloading {}", prog.file_name)
                        };
                    }
                    toast = Some(message.clone());
                }
            }
            "refresh_download" => {
                target_screen = "inspector".into();
                let prog = self.download_status();
                message = format_download_status(&prog, th);
            }
            "cancel_download" => {
                target_screen = "inspector".into();
                let cancelled = self.cancel_download();
                message = if cancelled {
                    if th { "ยกเลิกการดาวน์โหลดแล้ว".into() } else { "Download cancelled".into() }
                } else if th {
                    "ไม่มีการดาวน์โหลดที่ทำงานอยู่".into()
                } else {
                    "No active download".into()
                };
                toast = Some(message.clone());
            }
            "export_download" => {
                target_screen = "inspector".into();
                let prog = self.download_status();
                if prog.state == "completed" && !prog.file_path.is_empty() {
                    export_file_path = Some(prog.file_path);
                    export_file_name = Some(prog.file_name.clone());
                    message = if th {
                        format!("กำลังบันทึก {} ไปที่ Downloads...", prog.file_name)
                    } else {
                        format!("Saving {} to Downloads...", prog.file_name)
                    };
                } else {
                    ok = false;
                    message = if th {
                        "ยังไม่มีไฟล์ที่ดาวน์โหลดเสร็จ".into()
                    } else {
                        "No completed file to save".into()
                    };
                }
                toast = Some(message.clone());
            }
            other if other.starts_with("toggle_plugin:") => {
                let plugin_id = other.trim_start_matches("toggle_plugin:").to_string();
                let enable = value == "true";
                if let Ok(mut g) = self.inner.lock() {
                    if enable {
                        g.settings.disabled_plugins.retain(|id| id != &plugin_id);
                    } else if !g.settings.disabled_plugins.contains(&plugin_id) {
                        g.settings.disabled_plugins.push(plugin_id.clone());
                    }
                    save_settings(&self.settings_path, &g.settings);
                    let disabled: HashSet<String> =
                        g.settings.disabled_plugins.iter().cloned().collect();
                    let _ = g.plugins.reload(&disabled);
                    g.last_status = format!("{plugin_id} {}", if enable { "enabled" } else { "disabled" });
                }
                message = format!("Toggled {plugin_id}");
            }
            unknown => {
                ok = false;
                message = format!("Unknown action: {unknown}");
            }
        }

        let screen = self.render_screen(&target_screen);
        let resolved_lang = screen.lang.clone();
        UiActionResult {
            ok,
            message,
            screen,
            toast,
            lang: resolved_lang,
            floating_pill_enabled: self.is_floating_pill_enabled(),
            export_file_path,
            export_file_name,
        }
    }
}

fn format_download_status(prog: &DownloadProgress, th: bool) -> String {
    match prog.state.as_str() {
        "idle" => {
            if th {
                "พร้อมใช้งาน".into()
            } else {
                "Idle".into()
            }
        }
        "downloading" => {
            if prog.total_bytes > 0 {
                let pct = (prog.downloaded_bytes.saturating_mul(100)) / prog.total_bytes;
                format!(
                    "{}% ({:.2}/{:.2} MiB, {}x)",
                    pct,
                    prog.downloaded_bytes as f64 / (1024.0 * 1024.0),
                    prog.total_bytes as f64 / (1024.0 * 1024.0),
                    prog.connections.max(1)
                )
            } else {
                format!(
                    "{:.2} MiB...",
                    prog.downloaded_bytes as f64 / (1024.0 * 1024.0)
                )
            }
        }
        "completed" => {
            let mode = if prog.used_range {
                format!("{}x Range", prog.connections.max(1))
            } else {
                "1x".into()
            };
            let base = format!(
                "{} ({:.2} MiB • {mode})",
                prog.file_name,
                prog.downloaded_bytes as f64 / (1024.0 * 1024.0)
            );
            if prog.container_summary.is_empty() {
                base
            } else {
                format!("{base} • {}", prog.container_summary)
            }
        }
        "cancelled" => {
            if th { "ยกเลิกแล้ว".into() } else { "Cancelled".into() }
        }
        "failed" => format!("Failed: {}", prog.error),
        other => other.to_string(),
    }
}
