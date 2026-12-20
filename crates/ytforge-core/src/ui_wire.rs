//! Sunbird-inspired JSON UI-op batch schema (`ui_wire`).
//! Rust emits declarative screens; the thin Kotlin `YtForgeUiRenderer` renders native Android views.

use serde::{Deserialize, Serialize};

use crate::cache::CacheStats;
use crate::config::{UserSettings, SOURCE_APK_VERSION, YTFORGE_VERSION};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiScreen {
    pub screen_id: String,
    pub title: String,
    pub subtitle: String,
    pub version: String,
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
    pub floating_pill_enabled: bool,
}

fn nav_tabs(active_id: &str) -> Vec<UiTab> {
    vec![
        UiTab {
            id: "settings".into(),
            label: "Settings".into(),
            active: active_id == "settings",
        },
        UiTab {
            id: "plugins".into(),
            label: "Plugins".into(),
            active: active_id == "plugins",
        },
        UiTab {
            id: "inspector".into(),
            label: "Inspector".into(),
            active: active_id == "inspector",
        },
    ]
}

pub fn build_settings_screen(
    settings: &UserSettings,
    cache: &CacheStats,
    plugin_count: usize,
    last_status: &str,
    abi: &str,
    host_version: &str,
) -> UiScreen {
    UiScreen {
        screen_id: "settings".into(),
        title: "YTForge Rust Runtime".into(),
        subtitle: format!("Companion Morphe Loader • v{YTFORGE_VERSION}"),
        version: YTFORGE_VERSION.into(),
        tabs: nav_tabs("settings"),
        sections: vec![
            UiSection {
                title: "Built-in Modules".into(),
                nodes: vec![
                    UiNode::Toggle {
                        id: "toggle_dearrow".into(),
                        label: "DeArrow Branding".into(),
                        description: "Privacy-preserving SHA-256 prefix title/thumbnail lookup".into(),
                        checked: settings.dearrow_enabled,
                    },
                    UiNode::Toggle {
                        id: "toggle_ryd".into(),
                        label: "Return YouTube Dislike".into(),
                        description: "Community like/dislike ratio lookup with 429 backoff".into(),
                        checked: settings.ryd_enabled,
                    },
                    UiNode::Toggle {
                        id: "toggle_sponsorblock".into(),
                        label: "SponsorBlock Lookup".into(),
                        description: format!(
                            "Active categories: {}",
                            settings.sponsorblock_categories.join(", ")
                        ),
                        checked: settings.sponsorblock_enabled,
                    },
                ],
            },
            UiSection {
                title: "Overlay & Access".into(),
                nodes: vec![UiNode::Toggle {
                    id: "toggle_floating_pill".into(),
                    label: "Floating Mini-Pill".into(),
                    description: "Draggable quick-access pill inside YouTube (can be hidden anytime)".into(),
                    checked: settings.floating_pill_enabled,
                }],
            },
            UiSection {
                title: "SQLite Cache & Diagnostics".into(),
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
                        value: format!("{} fresh / {} total entries", cache.fresh_entries, cache.total_entries),
                    },
                    UiNode::StatusRow {
                        label: "Hybrid Plugins".into(),
                        value: format!("{plugin_count} loaded (QuickJS + wasmi)"),
                    },
                    UiNode::StatusRow {
                        label: "Runtime Status".into(),
                        value: last_status.into(),
                    },
                    UiNode::ActionButton {
                        id: "clear_cache".into(),
                        label: "Clear SQLite Cache".into(),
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
) -> UiScreen {
    let mut plugin_nodes: Vec<UiNode> = Vec::new();
    if plugins.is_empty() {
        plugin_nodes.push(UiNode::InfoCard {
            title: "No QuickJS plugins installed".into(),
            body: "Place .js plugins inside files/ytforge/plugins/ or install from an HTTPS SHA-256 index.json registry.".into(),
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
        title: "Hybrid Plugin Manager".into(),
        subtitle: "QuickJS (.js) + WebAssembly (wasmi .wasm) with capability gates".into(),
        version: YTFORGE_VERSION.into(),
        tabs: nav_tabs("plugins"),
        sections: vec![
            UiSection {
                title: "Installed Plugins".into(),
                nodes: plugin_nodes,
            },
            UiSection {
                title: "Registry & Hot-Reload".into(),
                nodes: vec![
                    UiNode::TextInput {
                        id: "registry_url".into(),
                        label: "HTTPS Registry URL (index.json)".into(),
                        hint: "https://example.com/plugins/index.json".into(),
                        value: settings.registry_url.clone(),
                        action_id: "sync_registry".into(),
                        action_label: "Verify & Sync".into(),
                    },
                    UiNode::ActionButton {
                        id: "reload_plugins".into(),
                        label: "Hot-Reload Local Plugins".into(),
                        style: "primary".into(),
                    },
                    UiNode::ActionButton {
                        id: "install_sample_plugin".into(),
                        label: "Install Sample JS Plugin (hello-video-info.js)".into(),
                        style: "secondary".into(),
                    },
                    UiNode::ActionButton {
                        id: "install_sample_wasm_plugin".into(),
                        label: "Install Sample WASM Plugin (wasm-video-counter.wasm)".into(),
                        style: "secondary".into(),
                    },
                    UiNode::StatusRow {
                        label: "Last Event".into(),
                        value: last_status.into(),
                    },
                ],
            },
        ],
    }
}

pub fn build_inspector_screen(
    last_video_id: &str,
    last_summary_title: &str,
    last_summary_body: &str,
    last_summary_badge: &str,
) -> UiScreen {
    let default_id = if last_video_id.is_empty() {
        "aqz-KE-bpKQ".to_string()
    } else {
        last_video_id.to_string()
    };
    UiScreen {
        screen_id: "inspector".into(),
        title: "Video Signal Inspector".into(),
        subtitle: "Live DeArrow • RYD • SponsorBlock • QuickJS Hooks".into(),
        version: YTFORGE_VERSION.into(),
        tabs: nav_tabs("inspector"),
        sections: vec![
            UiSection {
                title: "Lookup Video".into(),
                nodes: vec![
                    UiNode::TextInput {
                        id: "lookup_video_id".into(),
                        label: "YouTube Video ID or URL".into(),
                        hint: "aqz-KE-bpKQ".into(),
                        value: default_id,
                        action_id: "lookup_video".into(),
                        action_label: "Inspect".into(),
                    },
                    UiNode::ActionButton {
                        id: "lookup_sample".into(),
                        label: "Quick Test: Big Buck Bunny (aqz-KE-bpKQ)".into(),
                        style: "secondary".into(),
                    },
                ],
            },
            UiSection {
                title: "Latest Result".into(),
                nodes: vec![UiNode::InfoCard {
                    title: last_summary_title.into(),
                    body: last_summary_body.into(),
                    badge: last_summary_badge.into(),
                }],
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_ui_wire_nodes_cleanly() {
        let screen = build_settings_screen(
            &UserSettings::default(),
            &CacheStats {
                total_entries: 3,
                fresh_entries: 2,
                namespaces: vec![],
            },
            1,
            "ready",
            "arm64-v8a",
            "21.51.370",
        );
        let json = serde_json::to_string(&screen).unwrap();
        assert!(json.contains("\"kind\":\"toggle\""));
        assert!(json.contains("toggle_floating_pill"));
        assert!(json.contains("2 fresh / 3 total entries"));
    }
}
