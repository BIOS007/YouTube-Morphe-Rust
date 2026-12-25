//! Declarative JSON UI-op batch schema (`ui_wire`).
//! Rust emits declarative screens; the thin Java `YtForgeUiRenderer` renders native Android views.

use serde::{Deserialize, Serialize};

use crate::cache::{CachePerfStats, CacheStats, IndexStats};
use crate::config::{UserSettings, SOURCE_APK_VERSION, YTFORGE_VERSION};
use crate::fetcher::FetcherMetrics;
use crate::proxy::ProxyStats;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiScreen {
    pub screen_id: String,
    pub title: String,
    pub subtitle: String,
    pub version: String,
    #[serde(default)]
    pub lang: String,
    pub tabs: Vec<UiTab>,
    pub sections: Vec<UiSection>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiTab {
    pub id: String,
    pub label: String,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiSection {
    pub title: String,
    pub nodes: Vec<UiNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiChoiceOption {
    pub value: String,
    pub label: String,
    pub selected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UiNode {
    Toggle {
        id: String,
        label: String,
        #[serde(default)]
        description: String,
        checked: bool,
    },
    ActionButton {
        id: String,
        label: String,
        #[serde(default)]
        style: String,
    },
    ChoiceRow {
        id: String,
        label: String,
        options: Vec<UiChoiceOption>,
    },
    TextInput {
        id: String,
        label: String,
        hint: String,
        value: String,
        action_id: String,
        action_label: String,
    },
    StatusRow {
        label: String,
        value: String,
    },
    InfoCard {
        title: String,
        body: String,
        #[serde(default)]
        badge: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginSummaryUi {
    pub id: String,
    pub name: String,
    pub version: String,
    pub runtime: String,
    pub description: String,
    pub permissions: Vec<String>,
    pub enabled: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiActionResult {
    pub ok: bool,
    pub message: String,
    pub screen: UiScreen,
    #[serde(default)]
    pub toast: Option<String>,
    #[serde(default)]
    pub lang: String,
    pub floating_pill_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub export_file_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub export_file_name: Option<String>,
}

/// Normalize a user language preference into `"auto"`, `"th"`, or `"en"`.
pub fn normalize_lang_pref(pref: &str) -> &'static str {
    let lower = pref.trim().to_ascii_lowercase();
    if lower.starts_with("th") {
        "th"
    } else if lower.starts_with("en") {
        "en"
    } else {
        "auto"
    }
}

/// Resolve the effective UI language (`"th"` or `"en"`) from user preference and device locale.
pub fn resolve_lang(pref: &str, device_lang: &str) -> &'static str {
    match normalize_lang_pref(pref) {
        "th" => "th",
        "en" => "en",
        _ => {
            if device_lang.trim().to_ascii_lowercase().starts_with("th") {
                "th"
            } else {
                "en"
            }
        }
    }
}

fn pick<'a>(th: bool, th_text: &'a str, en_text: &'a str) -> &'a str {
    if th { th_text } else { en_text }
}

fn format_item_count(count: u64, th: bool) -> String {
    if th {
        format!("{count} รายการ")
    } else if count == 1 {
        "1 item".into()
    } else {
        format!("{count} items")
    }
}

fn language_choice_node(pref: &str, th: bool) -> UiNode {
    let normalized = normalize_lang_pref(pref);
    UiNode::ChoiceRow {
        id: "set_language".into(),
        label: pick(th, "ภาษา", "Language").into(),
        options: vec![
            UiChoiceOption {
                value: "auto".into(),
                label: pick(th, "อัตโนมัติ", "Auto").into(),
                selected: normalized == "auto",
            },
            UiChoiceOption {
                value: "th".into(),
                label: "ไทย".into(),
                selected: normalized == "th",
            },
            UiChoiceOption {
                value: "en".into(),
                label: "English".into(),
                selected: normalized == "en",
            },
        ],
    }
}

fn nav_tabs(active_id: &str, th: bool) -> Vec<UiTab> {
    vec![
        UiTab {
            id: "settings".into(),
            label: pick(th, "ตั้งค่า", "Settings").into(),
            active: active_id == "settings",
        },
        UiTab {
            id: "plugins".into(),
            label: pick(th, "ปลั๊กอิน", "Plugins").into(),
            active: active_id == "plugins",
        },
        UiTab {
            id: "inspector".into(),
            label: pick(th, "ตรวจสอบ", "Inspector").into(),
            active: active_id == "inspector",
        },
    ]
}

fn format_bytes_human(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.2} MiB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

pub fn build_settings_screen(
    settings: &UserSettings,
    cache: &CacheStats,
    plugin_count: usize,
    last_status: &str,
    abi: &str,
    host_version: &str,
    device_lang: &str,
) -> UiScreen {
    build_settings_screen_full(
        settings,
        cache,
        &CachePerfStats::default(),
        &FetcherMetrics::default(),
        &ProxyStats {
            running: false,
            listen_addr: String::new(),
            port: 0,
            total_requests: 0,
            filtered_responses: 0,
            blocked_requests: 0,
            last_error: None,
        },
        plugin_count,
        last_status,
        abi,
        host_version,
        device_lang,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn build_settings_screen_full(
    settings: &UserSettings,
    cache: &CacheStats,
    cache_perf: &CachePerfStats,
    fetcher_metrics: &FetcherMetrics,
    proxy_stats: &ProxyStats,
    plugin_count: usize,
    last_status: &str,
    abi: &str,
    host_version: &str,
    device_lang: &str,
) -> UiScreen {
    let lang = resolve_lang(&settings.language, device_lang);
    let th = lang == "th";

    if !settings.developer_mode {
        let count_text = format_item_count(cache.total_entries, th);
        let clear_label = if th {
            format!("ล้างแคชข้อมูล ({count_text})")
        } else {
            format!("Clear Cached Data ({count_text})")
        };

        return UiScreen {
            screen_id: "settings".into(),
            title: "YTForge".into(),
            subtitle: pick(th, "ตัวช่วยเสริม YouTube", "YouTube Companion").into(),
            version: YTFORGE_VERSION.into(),
            lang: lang.into(),
            tabs: Vec::new(),
            sections: vec![
                UiSection {
                    title: pick(th, "ฟีเจอร์หลัก", "Features").into(),
                    nodes: vec![
                        UiNode::Toggle {
                            id: "toggle_dearrow".into(),
                            label: pick(
                                th,
                                "ปรับชื่อและปกคลิปให้น่าเชื่อถือ",
                                "Cleaner Titles & Thumbnails",
                            )
                            .into(),
                            description: pick(
                                th,
                                "ลดชื่อคลิกเบตและเลือกปกคลิปที่ตรงกับเนื้อหา",
                                "Reduces clickbait titles and picks clearer thumbnails",
                            )
                            .into(),
                            checked: settings.dearrow_enabled,
                        },
                        UiNode::Toggle {
                            id: "toggle_ryd".into(),
                            label: pick(th, "แสดงจำนวน Dislike", "Show Dislike Counts").into(),
                            description: pick(
                                th,
                                "ดูยอดกดไม่ชอบโดยประมาณจากชุมชนผู้ใช้",
                                "Estimated community dislike counts for videos",
                            )
                            .into(),
                            checked: settings.ryd_enabled,
                        },
                        UiNode::Toggle {
                            id: "toggle_sponsorblock".into(),
                            label: pick(th, "ตรวจจับช่วงสปอนเซอร์", "Sponsor Segment Info").into(),
                            description: pick(
                                th,
                                "ช่วยระบุช่วงโฆษณาและช่วงเกริ่นนำในคลิป",
                                "Identifies sponsor reads, intros, and outros",
                            )
                            .into(),
                            checked: settings.sponsorblock_enabled,
                        },
                    ],
                },
                UiSection {
                    title: pick(th, "การแสดงผลและภาษา", "Display & Language").into(),
                    nodes: vec![
                        UiNode::Toggle {
                            id: "toggle_floating_pill".into(),
                            label: pick(th, "ปุ่มลัดลอยบนหน้าจอ", "Floating Quick Button").into(),
                            description: pick(
                                th,
                                "ปิดไว้เพื่อไม่บังหน้าจอ เปิดใหม่ได้จากทางลัดแอป YTForge",
                                "Off by default so it stays out of the way. Reopen from the YTForge app shortcut.",
                            )
                            .into(),
                            checked: settings.floating_pill_enabled,
                        },
                        language_choice_node(&settings.language, th),
                    ],
                },
                UiSection {
                    title: pick(th, "ข้อมูลและการตั้งค่าเพิ่มเติม", "Data & More").into(),
                    nodes: vec![
                        UiNode::StatusRow {
                            label: pick(th, "ข้อมูลที่บันทึกไว้", "Saved data").into(),
                            value: count_text,
                        },
                        UiNode::ActionButton {
                            id: "clear_cache".into(),
                            label: clear_label,
                            style: "secondary".into(),
                        },
                        UiNode::Toggle {
                            id: "toggle_developer_mode".into(),
                            label: pick(
                                th,
                                "โหมดนักพัฒนา (ปลั๊กอิน & ตรวจสอบ)",
                                "Developer Mode (Plugins & Inspector)",
                            )
                            .into(),
                            description: pick(
                                th,
                                "สำหรับผู้ใช้ขั้นสูงที่ต้องการจัดการส่วนเสริมและดูข้อมูลเชิงลึก",
                                "For power users who want plugins and video diagnostics",
                            )
                            .into(),
                            checked: false,
                        },
                    ],
                },
            ],
        };
    }

    UiScreen {
        screen_id: "settings".into(),
        title: "YTForge Rust Runtime".into(),
        subtitle: format!("Companion Morphe Loader • v{YTFORGE_VERSION}"),
        version: YTFORGE_VERSION.into(),
        lang: lang.into(),
        tabs: nav_tabs("settings", th),
        sections: vec![
            UiSection {
                title: pick(th, "โมดูลในตัว (Built-in Modules)", "Built-in Modules").into(),
                nodes: vec![
                    UiNode::Toggle {
                        id: "toggle_dearrow".into(),
                        label: pick(
                            th,
                            "DeArrow Branding",
                            "DeArrow Branding",
                        )
                        .into(),
                        description: pick(
                            th,
                            "ค้นหาชื่อและปกคลิปด้วย SHA-256 prefix เพื่อความเป็นส่วนตัว",
                            "Privacy-preserving SHA-256 prefix title/thumbnail lookup",
                        )
                        .into(),
                        checked: settings.dearrow_enabled,
                    },
                    UiNode::Toggle {
                        id: "toggle_ryd".into(),
                        label: "Return YouTube Dislike".into(),
                        description: pick(
                            th,
                            "ดึงสัดส่วน Like/Dislike จากชุมชน พร้อมระบบ 429 backoff",
                            "Community like/dislike ratio lookup with 429 backoff",
                        )
                        .into(),
                        checked: settings.ryd_enabled,
                    },
                    UiNode::Toggle {
                        id: "toggle_sponsorblock".into(),
                        label: "SponsorBlock Lookup".into(),
                        description: if th {
                            format!(
                                "หมวดที่เปิดใช้งาน: {}",
                                settings.sponsorblock_categories.join(", ")
                            )
                        } else {
                            format!(
                                "Active categories: {}",
                                settings.sponsorblock_categories.join(", ")
                            )
                        },
                        checked: settings.sponsorblock_enabled,
                    },
                    UiNode::Toggle {
                        id: "toggle_filter_pipeline".into(),
                        label: pick(
                            th,
                            "Metadata Filter Pipeline",
                            "Metadata Filter Pipeline",
                        )
                        .into(),
                        description: pick(
                            th,
                            "เปิดใช้ท่อกรองข้อมูลเมตาแบบ Rust (ทำความสะอาดชื่อ/ช่วงสปอนเซอร์ และรองรับปลั๊กอินกรองในอนาคต)",
                            "Enable extensible Rust metadata filter pipeline (sanitizes titles/segments and prepares InnerTube filter hooks)",
                        )
                        .into(),
                        checked: settings.filter_pipeline_enabled,
                    },
                    UiNode::Toggle {
                        id: "toggle_loopback_proxy".into(),
                        label: pick(
                            th,
                            "Loopback Filter Proxy (127.0.0.1)",
                            "Loopback Filter Proxy (127.0.0.1)",
                        )
                        .into(),
                        description: {
                            let state_label = if proxy_stats.running {
                                format!("ON (127.0.0.1:{})", proxy_stats.port)
                            } else {
                                "OFF".to_string()
                            };
                            if th {
                                format!(
                                    "{state_label} • req {} / filtered {} / blocked {} (พร็อกซีภายในเครื่องเท่านั้น ไม่มี TLS MITM)",
                                    proxy_stats.total_requests,
                                    proxy_stats.filtered_responses,
                                    proxy_stats.blocked_requests
                                )
                            } else {
                                format!(
                                    "{state_label} • req {} / filtered {} / blocked {} (localhost-only, no TLS MITM)",
                                    proxy_stats.total_requests,
                                    proxy_stats.filtered_responses,
                                    proxy_stats.blocked_requests
                                )
                            }
                        },
                        checked: settings.loopback_proxy_enabled,
                    },
                ],
            },
            UiSection {
                title: pick(th, "โอเวอร์เลย์ ภาษา และโหมด", "Overlay, Language & Mode").into(),
                nodes: vec![
                    UiNode::Toggle {
                        id: "toggle_floating_pill".into(),
                        label: pick(th, "ปุ่มลัดลอย (Floating Mini-Pill)", "Floating Mini-Pill")
                            .into(),
                        description: pick(
                            th,
                            "ปุ่มลัดลากได้ภายใน YouTube (กดค้างเพื่อซ่อน เปิดใหม่ได้จากทางลัดแอป)",
                            "Draggable quick-access pill inside YouTube (long-press to hide)",
                        )
                        .into(),
                        checked: settings.floating_pill_enabled,
                    },
                    language_choice_node(&settings.language, th),
                    UiNode::Toggle {
                        id: "toggle_developer_mode".into(),
                        label: pick(
                            th,
                            "โหมดนักพัฒนา (ปลั๊กอิน & ตรวจสอบ)",
                            "Developer Mode (Plugins & Inspector)",
                        )
                        .into(),
                        description: pick(
                            th,
                            "ปิดเพื่อกลับสู่หน้าจอตั้งค่าแบบเรียบง่ายสำหรับผู้ใช้ทั่วไป",
                            "Turn off to return to the clean Simple Mode settings screen",
                        )
                        .into(),
                        checked: true,
                    },
                ],
            },
            UiSection {
                title: pick(
                    th,
                    "ประสิทธิภาพและเทเลเมทรี (Performance & Telemetry)",
                    "Performance & Telemetry",
                )
                .into(),
                nodes: vec![
                    UiNode::StatusRow {
                        label: "Loopback Proxy".into(),
                        value: format!(
                            "{} • req {} / filtered {} / blocked {}",
                            if proxy_stats.running {
                                format!("ON (127.0.0.1:{})", proxy_stats.port)
                            } else {
                                "OFF".to_string()
                            },
                            proxy_stats.total_requests,
                            proxy_stats.filtered_responses,
                            proxy_stats.blocked_requests
                        ),
                    },
                    UiNode::StatusRow {
                        label: "SQLite Engine".into(),
                        value: format!(
                            "{} • {}B page • {} • {} kv / {} idx",
                            if cache_perf.wal_enabled { "WAL" } else { "DELETE" },
                            cache_perf.page_size,
                            format_bytes_human(cache_perf.db_bytes),
                            cache_perf.cache_entries,
                            cache_perf.indexed_videos
                        ),
                    },
                    UiNode::StatusRow {
                        label: "Fetcher Pool".into(),
                        value: format!(
                            "{} req • {} coalesced • {} cache_hits • {} net • {} avg ms",
                            fetcher_metrics.total_requests,
                            fetcher_metrics.coalesced_hits,
                            fetcher_metrics.cache_hit_videos,
                            fetcher_metrics.network_fetches,
                            fetcher_metrics.avg_latency_ms
                        ),
                    },
                    UiNode::ActionButton {
                        id: "optimize_cache".into(),
                        label: pick(
                            th,
                            "ปรับแต่ง SQLite (PRAGMA optimize)",
                            "Optimize SQLite (PRAGMA optimize)",
                        )
                        .into(),
                        style: "secondary".into(),
                    },
                ],
            },
            UiSection {
                title: pick(th, "SQLite Cache & การวินิจฉัย", "SQLite Cache & Diagnostics").into(),
                nodes: vec![
                    UiNode::StatusRow {
                        label: "Host App".into(),
                        value: format!("{host_version} (target {SOURCE_APK_VERSION})"),
                    },
                    UiNode::StatusRow {
                        label: "Native ABI".into(),
                        value: abi.into(),
                    },
                    UiNode::StatusRow {
                        label: "SQLite Cache".into(),
                        value: format!(
                            "{} fresh / {} total entries",
                            cache.fresh_entries, cache.total_entries
                        ),
                    },
                    UiNode::StatusRow {
                        label: "Hybrid Plugins".into(),
                        value: format!("{plugin_count} loaded (QuickJS + wasmi)"),
                    },
                    UiNode::StatusRow {
                        label: pick(th, "สถานะรันไทม์", "Runtime Status").into(),
                        value: last_status.into(),
                    },
                    UiNode::ActionButton {
                        id: "clear_cache".into(),
                        label: pick(th, "ล้างแคช SQLite", "Clear SQLite Cache").into(),
                        style: "secondary".into(),
                    },
                ],
            },
        ],
    }
}

pub fn build_plugins_screen(
    settings: &UserSettings,
    plugins: &[PluginSummaryUi],
    last_status: &str,
    device_lang: &str,
) -> UiScreen {
    let lang = resolve_lang(&settings.language, device_lang);
    let th = lang == "th";

    let mut plugin_nodes: Vec<UiNode> = Vec::new();
    if plugins.is_empty() {
        plugin_nodes.push(UiNode::InfoCard {
            title: pick(
                th,
                "ยังไม่มีปลั๊กอิน QuickJS / WASM ที่ติดตั้ง",
                "No QuickJS or WASM plugins installed",
            )
            .into(),
            body: pick(
                th,
                "วางไฟล์ .js หรือ .wasm ใน files/ytforge/plugins/ หรือติดตั้งจาก HTTPS Registry index.json ที่ยืนยัน SHA-256",
                "Place .js or .wasm plugins inside files/ytforge/plugins/ or install from an HTTPS SHA-256 index.json registry.",
            )
            .into(),
            badge: "EMPTY".into(),
        });
    } else {
        for p in plugins {
            let perms = if p.permissions.is_empty() {
                "none".to_string()
            } else {
                p.permissions.join(", ")
            };
            let mut desc = format!("v{} • {}", p.version, p.description);
            desc.push_str(&format!("\nPermissions: {perms}"));
            if let Some(err) = &p.error {
                desc.push_str(&format!("\nError: {err}"));
            }
            plugin_nodes.push(UiNode::Toggle {
                id: format!("toggle_plugin:{}", p.id),
                label: format!("[{}] {}", p.runtime, p.name),
                description: desc,
                checked: p.enabled,
            });
        }
    }

    UiScreen {
        screen_id: "plugins".into(),
        title: pick(th, "จัดการปลั๊กอิน (Hybrid Plugins)", "Hybrid Plugin Manager").into(),
        subtitle: "QuickJS (.js) + WebAssembly (wasmi .wasm) with capability gates".into(),
        version: YTFORGE_VERSION.into(),
        lang: lang.into(),
        tabs: nav_tabs("plugins", th),
        sections: vec![
            UiSection {
                title: pick(th, "ปลั๊กอินที่ติดตั้ง", "Installed Plugins").into(),
                nodes: plugin_nodes,
            },
            UiSection {
                title: pick(th, "รีจิสทรีและโหลดใหม่ (Registry)", "Registry & Hot-Reload").into(),
                nodes: vec![
                    UiNode::TextInput {
                        id: "registry_url".into(),
                        label: "HTTPS Registry URL (index.json)".into(),
                        hint: "https://example.com/plugins/index.json".into(),
                        value: settings.registry_url.clone(),
                        action_id: "sync_registry".into(),
                        action_label: pick(th, "ตรวจสอบและซิงก์", "Verify & Sync").into(),
                    },
                    UiNode::ActionButton {
                        id: "reload_plugins".into(),
                        label: pick(th, "โหลดปลั๊กอินในเครื่องใหม่", "Hot-Reload Local Plugins")
                            .into(),
                        style: "primary".into(),
                    },
                    UiNode::ActionButton {
                        id: "install_sample_plugin".into(),
                        label: pick(
                            th,
                            "ติดตั้งปลั๊กอินตัวอย่าง JS (hello-video-info.js)",
                            "Install Sample JS Plugin (hello-video-info.js)",
                        )
                        .into(),
                        style: "secondary".into(),
                    },
                    UiNode::ActionButton {
                        id: "install_sample_wasm_plugin".into(),
                        label: pick(
                            th,
                            "ติดตั้งปลั๊กอินตัวอย่าง WASM (wasm-video-counter.wasm)",
                            "Install Sample WASM Plugin (wasm-video-counter.wasm)",
                        )
                        .into(),
                        style: "secondary".into(),
                    },
                    UiNode::StatusRow {
                        label: pick(th, "เหตุการณ์ล่าสุด", "Last Event").into(),
                        value: last_status.into(),
                    },
                ],
            },
        ],
    }
}

pub fn build_inspector_screen(
    settings: &UserSettings,
    last_video_id: &str,
    last_summary_title: &str,
    last_summary_body: &str,
    last_summary_badge: &str,
    device_lang: &str,
) -> UiScreen {
    build_inspector_screen_with_search(
        settings,
        last_video_id,
        last_summary_title,
        last_summary_body,
        last_summary_badge,
        "",
        "",
        &IndexStats::default(),
        device_lang,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn build_inspector_screen_with_search(
    settings: &UserSettings,
    last_video_id: &str,
    last_summary_title: &str,
    last_summary_body: &str,
    last_summary_badge: &str,
    search_query: &str,
    search_results_body: &str,
    index_stats: &IndexStats,
    device_lang: &str,
) -> UiScreen {
    build_inspector_screen_full(
        settings,
        last_video_id,
        last_summary_title,
        last_summary_body,
        last_summary_badge,
        search_query,
        search_results_body,
        index_stats,
        "",
        "",
        "",
        "",
        false,
        device_lang,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn build_inspector_screen_full(
    settings: &UserSettings,
    last_video_id: &str,
    last_summary_title: &str,
    last_summary_body: &str,
    last_summary_badge: &str,
    search_query: &str,
    search_results_body: &str,
    index_stats: &IndexStats,
    stream_url: &str,
    stream_summary_body: &str,
    stream_badge: &str,
    download_status_body: &str,
    can_export_download: bool,
    device_lang: &str,
) -> UiScreen {
    let lang = resolve_lang(&settings.language, device_lang);
    let th = lang == "th";
    let default_id = if last_video_id.is_empty() {
        "aqz-KE-bpKQ".to_string()
    } else {
        last_video_id.to_string()
    };
    let search_body = if search_results_body.trim().is_empty() {
        if th {
            "พิมพ์คำค้นหาแล้วแตะค้นหาเพื่อดูคลิปหรือคำบรรยายที่บันทึกไว้"
        } else {
            "Enter keywords and tap Search to look up saved videos and captions."
        }
    } else {
        search_results_body
    };
    let stream_body = if stream_summary_body.trim().is_empty() {
        if th {
            "วางลิงก์ไฟล์วิดีโอ เสียง หรือรายการเล่นโดยตรงเพื่อตรวจสอบและบันทึก"
        } else {
            "Paste a direct media or playlist link to inspect and save it."
        }
    } else {
        stream_summary_body
    };
    let stream_badge_eff = if stream_badge.trim().is_empty() {
        pick(th, "พร้อม", "READY")
    } else {
        stream_badge
    };
    let dl_body = if download_status_body.trim().is_empty() {
        pick(th, "ยังไม่มีการดาวน์โหลด", "No download started yet")
    } else {
        download_status_body
    };

    if !settings.developer_mode {
        return UiScreen {
            screen_id: "inspector".into(),
            title: pick(th, "ข้อมูลคลิป", "Video Info").into(),
            subtitle: pick(
                th,
                "ตรวจดูชื่อคลิป ยอด Dislike และช่วงสปอนเซอร์",
                "Check title, dislike counts, and sponsor info",
            )
            .into(),
            version: YTFORGE_VERSION.into(),
            lang: lang.into(),
            tabs: Vec::new(),
            sections: vec![
                UiSection {
                    title: pick(th, "ค้นหาคลิป", "Look Up a Video").into(),
                    nodes: vec![
                        UiNode::TextInput {
                            id: "lookup_video_id".into(),
                            label: pick(th, "รหัสหรือลิงก์วิดีโอ YouTube", "YouTube Video ID or Link")
                                .into(),
                            hint: "aqz-KE-bpKQ".into(),
                            value: default_id,
                            action_id: "lookup_video".into(),
                            action_label: pick(th, "ตรวจสอบ", "Check").into(),
                        },
                        UiNode::ActionButton {
                            id: "back_to_settings".into(),
                            label: pick(th, "กลับไปหน้าตั้งค่า", "Back to Settings").into(),
                            style: "secondary".into(),
                        },
                    ],
                },
                UiSection {
                    title: pick(th, "ผลลัพธ์ล่าสุด", "Latest Result").into(),
                    nodes: vec![UiNode::InfoCard {
                        title: last_summary_title.into(),
                        body: last_summary_body.into(),
                        badge: last_summary_badge.into(),
                    }],
                },
                UiSection {
                    title: pick(th, "ค้นหาคลิปที่เคยดู", "Search Saved Videos").into(),
                    nodes: vec![
                        UiNode::TextInput {
                            id: "search_history_query".into(),
                            label: pick(th, "คำค้นหาจากชื่อคลิปหรือคำบรรยาย", "Title or caption keywords")
                                .into(),
                            hint: pick(th, "เช่น rust หรือ เว้นว่างเพื่อดูล่าสุด", "e.g. rust or leave blank for recent")
                                .into(),
                            value: search_query.into(),
                            action_id: "search_index".into(),
                            action_label: pick(th, "ค้นหา", "Search").into(),
                        },
                        UiNode::InfoCard {
                            title: pick(th, "ผลการค้นหา", "Search Results").into(),
                            body: search_body.into(),
                            badge: format_item_count(index_stats.indexed_videos, th),
                        },
                    ],
                },
                UiSection {
                    title: pick(th, "บันทึกวิดีโอหรือเสียง", "Save Media").into(),
                    nodes: {
                        let mut n = vec![
                            UiNode::TextInput {
                                id: "stream_url_input".into(),
                                label: pick(th, "ลิงก์ไฟล์วิดีโอหรือเสียงโดยตรง", "Direct video or audio link").into(),
                                hint: "https://.../video.mp4".into(),
                                value: stream_url.into(),
                                action_id: "inspect_streams".into(),
                                action_label: pick(th, "ตรวจลิงก์", "Check Link").into(),
                            },
                            UiNode::InfoCard {
                                title: pick(th, "รายละเอียดไฟล์", "Media Details").into(),
                                body: stream_body.into(),
                                badge: stream_badge_eff.into(),
                            },
                            UiNode::ActionButton {
                                id: "download_stream".into(),
                                label: pick(th, "ดาวน์โหลดไฟล์", "Download File").into(),
                                style: "primary".into(),
                            },
                            UiNode::StatusRow {
                                label: pick(th, "สถานะ", "Status").into(),
                                value: dl_body.into(),
                            },
                        ];
                        if can_export_download {
                            n.push(UiNode::ActionButton {
                                id: "export_download".into(),
                                label: pick(th, "บันทึกไปที่โฟลเดอร์ Downloads", "Save to Downloads").into(),
                                style: "secondary".into(),
                            });
                        }
                        n
                    },
                },
            ],
        };
    }

    let fts_badge = if index_stats.fts_enabled {
        "FTS5"
    } else {
        "LIKE"
    };

    UiScreen {
        screen_id: "inspector".into(),
        title: pick(th, "ตรวจสอบสัญญาณวิดีโอ (Inspector)", "Video Signal Inspector").into(),
        subtitle: "Live DeArrow • RYD • SponsorBlock • SQLite FTS5 • QuickJS + wasmi".into(),
        version: YTFORGE_VERSION.into(),
        lang: lang.into(),
        tabs: nav_tabs("inspector", th),
        sections: vec![
            UiSection {
                title: pick(th, "ค้นหาวิดีโอ (Lookup Video)", "Lookup Video").into(),
                nodes: vec![
                    UiNode::TextInput {
                        id: "lookup_video_id".into(),
                        label: pick(th, "YouTube Video ID หรือ URL", "YouTube Video ID or URL")
                            .into(),
                        hint: "aqz-KE-bpKQ".into(),
                        value: default_id,
                        action_id: "lookup_video".into(),
                        action_label: pick(th, "ตรวจสอบ", "Inspect").into(),
                    },
                    UiNode::ActionButton {
                        id: "lookup_sample".into(),
                        label: pick(
                            th,
                            "ทดสอบด่วน: Big Buck Bunny (aqz-KE-bpKQ)",
                            "Quick Test: Big Buck Bunny (aqz-KE-bpKQ)",
                        )
                        .into(),
                        style: "secondary".into(),
                    },
                ],
            },
            UiSection {
                title: pick(th, "ผลลัพธ์ล่าสุด", "Latest Result").into(),
                nodes: vec![UiNode::InfoCard {
                    title: last_summary_title.into(),
                    body: last_summary_body.into(),
                    badge: last_summary_badge.into(),
                }],
            },
            UiSection {
                title: pick(th, "ค้นหาในแคช SQLite FTS5 & Transcript", "SQLite FTS5 History & Transcript Search").into(),
                nodes: vec![
                    UiNode::StatusRow {
                        label: "Indexed Videos / Transcripts".into(),
                        value: format!(
                            "{} / {} (cap {}, {}d)",
                            index_stats.indexed_videos,
                            index_stats.with_transcripts,
                            settings.fts_max_entries,
                            settings.fts_retention_days
                        ),
                    },
                    UiNode::TextInput {
                        id: "search_history_query".into(),
                        label: pick(th, "ค้นหาชื่อคลิป, ช่อง, หรือคำบรรยาย", "Search titles, channels, or transcripts")
                            .into(),
                        hint: "rust / video ID / blank = recent".into(),
                        value: search_query.into(),
                        action_id: "search_index".into(),
                        action_label: pick(th, "ค้นหา FTS5", "Search FTS5").into(),
                    },
                    UiNode::InfoCard {
                        title: pick(th, "ผลลัพธ์ FTS5", "FTS5 Search Results").into(),
                        body: search_body.into(),
                        badge: fts_badge.into(),
                    },
                    UiNode::ActionButton {
                        id: "clear_history".into(),
                        label: pick(
                            th,
                            "ล้างดัชนีค้นหา (Clear FTS5 Index)",
                            "Clear Search Index (FTS5)",
                        )
                        .into(),
                        style: "secondary".into(),
                    },
                ],
            },
            UiSection {
                title: pick(
                    th,
                    "ตรวจสอบสตรีม & ดาวน์โหลด (Pure-Rust)",
                    "Native Rust Stream Inspector & Downloader",
                )
                .into(),
                nodes: {
                    let mut n = vec![
                        UiNode::TextInput {
                            id: "stream_url_input".into(),
                            label: pick(
                                th,
                                "URL วิดีโอ/MP4/WebM/HLS (.m3u8) หรือ YouTube URL",
                                "Direct MP4/WebM/HLS (.m3u8) URL, YouTube URL, or player JSON",
                            )
                            .into(),
                            hint: "https://example.com/video.mp4".into(),
                            value: stream_url.into(),
                            action_id: "inspect_streams".into(),
                            action_label: pick(th, "ตรวจสตรีม", "Inspect Streams").into(),
                        },
                        UiNode::InfoCard {
                            title: pick(th, "รายการสตรีมที่พบ", "Detected Streams").into(),
                            body: stream_body.into(),
                            badge: stream_badge_eff.into(),
                        },
                        UiNode::ActionButton {
                            id: "download_stream".into(),
                            label: pick(
                                th,
                                "ดาวน์โหลดแบบ Range (4 Connections • Pure Rust)",
                                "Download (4x Range • Pure Rust)",
                            )
                            .into(),
                            style: "primary".into(),
                        },
                        UiNode::StatusRow {
                            label: "Download / Remux".into(),
                            value: dl_body.into(),
                        },
                        UiNode::ActionButton {
                            id: "refresh_download".into(),
                            label: pick(th, "รีเฟรชสถานะดาวน์โหลด", "Refresh Download Status").into(),
                            style: "secondary".into(),
                        },
                        UiNode::ActionButton {
                            id: "cancel_download".into(),
                            label: pick(th, "ยกเลิกการดาวน์โหลด", "Cancel Download").into(),
                            style: "secondary".into(),
                        },
                    ];
                    if can_export_download {
                        n.push(UiNode::ActionButton {
                            id: "export_download".into(),
                            label: pick(
                                th,
                                "ส่งออกไปยัง Download/YTForge (MediaStore)",
                                "Export to Download/YTForge (MediaStore)",
                            )
                            .into(),
                            style: "primary".into(),
                        });
                    }
                    n
                },
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_cache() -> CacheStats {
        CacheStats {
            total_entries: 3,
            fresh_entries: 2,
            namespaces: vec![],
        }
    }

    fn visible_strings(screen: &UiScreen) -> Vec<String> {
        let mut out = vec![screen.title.clone(), screen.subtitle.clone()];
        for tab in &screen.tabs {
            out.push(tab.label.clone());
        }
        for sec in &screen.sections {
            out.push(sec.title.clone());
            for node in &sec.nodes {
                match node {
                    UiNode::Toggle { label, description, .. } => {
                        out.push(label.clone());
                        out.push(description.clone());
                    }
                    UiNode::ActionButton { label, .. } => out.push(label.clone()),
                    UiNode::ChoiceRow { label, options, .. } => {
                        out.push(label.clone());
                        for opt in options {
                            out.push(opt.label.clone());
                        }
                    }
                    UiNode::TextInput { label, hint, action_label, .. } => {
                        out.push(label.clone());
                        out.push(hint.clone());
                        out.push(action_label.clone());
                    }
                    UiNode::StatusRow { label, value } => {
                        out.push(label.clone());
                        out.push(value.clone());
                    }
                    UiNode::InfoCard { title, body, badge } => {
                        out.push(title.clone());
                        out.push(body.clone());
                        out.push(badge.clone());
                    }
                }
            }
        }
        out
    }

    fn assert_no_simple_mode_jargon(screen: &UiScreen) {
        let visible = visible_strings(screen).join("\n").to_ascii_lowercase();
        for banned in [
            "quickjs",
            "wasmi",
            "wasm",
            "sha-256",
            "429 backoff",
            "backoff",
            "sqlite",
            "index.json",
            "morphe",
            "rust runtime",
            "native abi",
            "dearrow",
            "sponsorblock",
            "loopback",
            "proxy",
            "pragma",
            "mmap",
            "telemetry",
            "fetcher",
        ] {
            assert!(
                !visible.contains(banned),
                "Simple Mode leaked technical jargon '{banned}' in visible text: {visible}"
            );
        }
    }

    #[test]
    fn resolves_language_from_preference_and_device_locale() {
        assert_eq!(resolve_lang("auto", "th"), "th");
        assert_eq!(resolve_lang("auto", "th-TH"), "th");
        assert_eq!(resolve_lang("auto", "en-US"), "en");
        assert_eq!(resolve_lang("auto", "ja-JP"), "en");
        assert_eq!(resolve_lang("th", "en-US"), "th");
        assert_eq!(resolve_lang("en", "th-TH"), "en");
    }

    #[test]
    fn simple_mode_english_hides_tabs_and_jargon() {
        let settings = UserSettings::default();
        let screen = build_settings_screen(&settings, &sample_cache(), 2, "ready", "arm64-v8a", "21.35.448", "en");
        assert_eq!(screen.lang, "en");
        assert!(screen.tabs.is_empty());
        assert_eq!(screen.subtitle, "YouTube Companion");

        let json = serde_json::to_string(&screen).unwrap();
        assert_no_simple_mode_jargon(&screen);
        assert!(json.contains("Cleaner Titles & Thumbnails"));
        assert!(json.contains("Show Dislike Counts"));
        assert!(json.contains("Sponsor Segment Info"));
        assert!(json.contains("Floating Quick Button"));
        assert!(json.contains("Clear Cached Data (3 items)"));
        assert!(json.contains("Developer Mode (Plugins & Inspector)"));
        assert!(json.contains("\"kind\":\"choice_row\""));
        assert!(json.contains("\"checked\":false"));
    }

    #[test]
    fn simple_mode_thai_hides_tabs_and_jargon() {
        let settings = UserSettings::default();
        let screen = build_settings_screen(&settings, &sample_cache(), 2, "ready", "x86_64", "21.35.448", "th-TH");
        assert_eq!(screen.lang, "th");
        assert!(screen.tabs.is_empty());
        assert_eq!(screen.subtitle, "ตัวช่วยเสริม YouTube");

        let json = serde_json::to_string(&screen).unwrap();
        assert_no_simple_mode_jargon(&screen);
        assert!(json.contains("ปรับชื่อและปกคลิปให้น่าเชื่อถือ"));
        assert!(json.contains("แสดงจำนวน Dislike"));
        assert!(json.contains("ตรวจจับช่วงสปอนเซอร์"));
        assert!(json.contains("ปุ่มลัดลอยบนหน้าจอ"));
        assert!(json.contains("ปิดไว้เพื่อไม่บังหน้าจอ เปิดใหม่ได้จากทางลัดแอป YTForge"));
        assert!(json.contains("ล้างแคชข้อมูล (3 รายการ)"));
        assert!(json.contains("โหมดนักพัฒนา (ปลั๊กอิน & ตรวจสอบ)"));
        assert!(json.contains("อัตโนมัติ"));
    }

    #[test]
    fn simple_mode_inspector_stays_clean_with_back_button() {
        let settings = UserSettings::default();
        let screen = build_inspector_screen(&settings, "aqz-KE-bpKQ", "Video", "Summary", "OK", "th");
        assert!(screen.tabs.is_empty());
        let json = serde_json::to_string(&screen).unwrap();
        assert_no_simple_mode_jargon(&screen);
        assert!(json.contains("back_to_settings"));
        assert!(json.contains("กลับไปหน้าตั้งค่า"));
    }

    #[test]
    fn developer_mode_exposes_three_tabs_and_full_diagnostics_in_en_and_th() {
        let mut settings = UserSettings::default();
        settings.developer_mode = true;

        let en_screen = build_settings_screen_full(
            &settings,
            &sample_cache(),
            &CachePerfStats {
                wal_enabled: true,
                page_size: 4096,
                db_bytes: 32_768,
                cache_entries: 3,
                indexed_videos: 7,
            },
            &FetcherMetrics {
                total_requests: 12,
                coalesced_hits: 3,
                cache_hit_videos: 5,
                network_fetches: 9,
                avg_latency_ms: 42,
            },
            &ProxyStats {
                running: true,
                listen_addr: "127.0.0.1:41234".into(),
                port: 41234,
                total_requests: 8,
                filtered_responses: 4,
                blocked_requests: 1,
                last_error: None,
            },
            2,
            "ready",
            "arm64-v8a",
            "21.51.370",
            "en",
        );
        assert_eq!(en_screen.tabs.len(), 3);
        assert_eq!(en_screen.tabs[0].label, "Settings");
        assert_eq!(en_screen.tabs[1].label, "Plugins");
        assert_eq!(en_screen.tabs[2].label, "Inspector");
        let en_json = serde_json::to_string(&en_screen).unwrap();
        assert!(en_json.contains("QuickJS + wasmi"));
        assert!(en_json.contains("2 fresh / 3 total entries"));
        assert!(en_json.contains("Host App"));
        assert!(en_json.contains("Native ABI"));
        assert!(en_json.contains("SHA-256"));
        assert!(en_json.contains("429 backoff"));
        assert!(en_json.contains("toggle_loopback_proxy"));
        assert!(en_json.contains("ON (127.0.0.1:41234)"));
        assert!(en_json.contains("Performance & Telemetry"));
        assert!(en_json.contains("SQLite Engine"));
        assert!(en_json.contains("WAL"));
        assert!(en_json.contains("Fetcher Pool"));
        assert!(en_json.contains("12 req"));
        assert!(en_json.contains("optimize_cache"));

        let th_plugins = build_plugins_screen(&settings, &[], "ready", "th");
        assert_eq!(th_plugins.tabs.len(), 3);
        assert_eq!(th_plugins.tabs[0].label, "ตั้งค่า");
        assert_eq!(th_plugins.tabs[1].label, "ปลั๊กอิน");
        assert_eq!(th_plugins.tabs[2].label, "ตรวจสอบ");
        let th_plugins_json = serde_json::to_string(&th_plugins).unwrap();
        assert!(th_plugins_json.contains("index.json"));
        assert!(th_plugins_json.contains("hello-video-info.js"));
        assert!(th_plugins_json.contains("wasm-video-counter.wasm"));

        let insp = build_inspector_screen(&settings, "aqz-KE-bpKQ", "Title", "Body", "LIVE OK", "en");
        assert_eq!(insp.tabs.len(), 3);
        assert!(serde_json::to_string(&insp).unwrap().contains("QuickJS + wasmi"));
    }
}
