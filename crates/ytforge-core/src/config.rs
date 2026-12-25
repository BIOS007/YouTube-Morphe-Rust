//! Central configuration for YTForge (companion Morphe Rust Loader).
//! Base target: `com.google.android.youtube` v21.35.x - v21.51.370+.
//! Unconfirmed credentials (`innertube_api_key`, `po_token`) stay strictly `Option<String>` (`None`).

use serde::{Deserialize, Serialize};

pub const YTFORGE_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const SOURCE_APK_VERSION: &str = "21.51.370";
pub const SOURCE_APK_VERSION_CODE: u32 = 1561325216;

pub const SPONSORBLOCK_BASE_URL: &str = "https://sponsor.ajay.app";
pub const RYD_BASE_URL: &str = "https://returnyoutubedislikeapi.com";
pub const DEARROW_THUMBNAIL_BASE_URL: &str = "https://dearrow-thumb.ajay.app/api/v1/getThumbnail";

pub const DEFAULT_HTTP_TIMEOUT_MS: u64 = 10_000;
pub const DEFAULT_CONNECT_TIMEOUT_MS: u64 = 7_000;
pub const DEFAULT_DEARROW_TIMEOUT_MS: u64 = 4_000;
pub const DEFAULT_RYD_TIMEOUT_MS: u64 = 5_000;
pub const DEFAULT_SPONSORBLOCK_TIMEOUT_MS: u64 = 5_000;
pub const DEFAULT_MAX_BATCH_SIZE: usize = 20;

pub const DEFAULT_DEARROW_TTL_SECS: i64 = 3_600;
pub const DEFAULT_RYD_TTL_SECS: i64 = 1_800;
pub const DEFAULT_SPONSORBLOCK_TTL_SECS: i64 = 1_800;

pub const DEFAULT_FTS_MAX_ENTRIES: usize = 500;
pub const DEFAULT_FTS_RETENTION_DAYS: i64 = 90;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub sponsorblock_base_url: String,
    pub ryd_base_url: String,
    pub http_timeout_ms: u64,
    pub connect_timeout_ms: u64,
    pub dearrow_timeout_ms: u64,
    pub ryd_timeout_ms: u64,
    pub sponsorblock_timeout_ms: u64,
    pub max_batch_size: usize,
    /// Never hardcoded or fabricated; always optional.
    pub innertube_api_key: Option<String>,
    /// Never hardcoded or fabricated; always optional.
    pub po_token: Option<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            sponsorblock_base_url: SPONSORBLOCK_BASE_URL.to_string(),
            ryd_base_url: RYD_BASE_URL.to_string(),
            http_timeout_ms: DEFAULT_HTTP_TIMEOUT_MS,
            connect_timeout_ms: DEFAULT_CONNECT_TIMEOUT_MS,
            dearrow_timeout_ms: DEFAULT_DEARROW_TIMEOUT_MS,
            ryd_timeout_ms: DEFAULT_RYD_TIMEOUT_MS,
            sponsorblock_timeout_ms: DEFAULT_SPONSORBLOCK_TIMEOUT_MS,
            max_batch_size: DEFAULT_MAX_BATCH_SIZE,
            innertube_api_key: None,
            po_token: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UserSettings {
    pub dearrow_enabled: bool,
    pub ryd_enabled: bool,
    pub sponsorblock_enabled: bool,
    pub floating_pill_enabled: bool,
    pub floating_pill_x: i32,
    pub floating_pill_y: i32,
    pub developer_mode: bool,
    /// Developer Mode toggle: enables the extensible Rust Response/Metadata Filter Pipeline.
    pub filter_pipeline_enabled: bool,
    /// Developer Mode toggle: enables the opt-in localhost-only Loopback Filter Proxy (`127.0.0.1`).
    #[serde(default)]
    pub loopback_proxy_enabled: bool,
    /// Maximum number of videos retained in the local SQLite FTS5 search index.
    pub fts_max_entries: usize,
    /// Retention window in days for indexed video history and cached transcripts.
    pub fts_retention_days: i64,
    /// `"auto"` (follow device locale), `"th"`, or `"en"`.
    pub language: String,
    pub registry_url: String,
    pub sponsorblock_categories: Vec<String>,
    pub disabled_plugins: Vec<String>,
}

impl Default for UserSettings {
    fn default() -> Self {
        Self {
            dearrow_enabled: true,
            ryd_enabled: true,
            sponsorblock_enabled: true,
            floating_pill_enabled: false,
            floating_pill_x: 24,
            floating_pill_y: 260,
            developer_mode: false,
            filter_pipeline_enabled: false,
            loopback_proxy_enabled: false,
            fts_max_entries: DEFAULT_FTS_MAX_ENTRIES,
            fts_retention_days: DEFAULT_FTS_RETENTION_DAYS,
            language: "auto".to_string(),
            registry_url: String::new(),
            sponsorblock_categories: vec![
                "sponsor".to_string(),
                "selfpromo".to_string(),
                "interaction".to_string(),
                "intro".to_string(),
                "outro".to_string(),
            ],
            disabled_plugins: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_friendly_for_new_users() {
        let s = UserSettings::default();
        assert!(s.dearrow_enabled);
        assert!(s.ryd_enabled);
        assert!(s.sponsorblock_enabled);
        assert!(!s.floating_pill_enabled);
        assert!(!s.developer_mode);
        assert!(!s.loopback_proxy_enabled);
        assert_eq!(s.language, "auto");
    }

    #[test]
    fn upgrades_v020_settings_json_cleanly() {
        let legacy = r#"{
            "dearrow_enabled": true,
            "ryd_enabled": false,
            "sponsorblock_enabled": true,
            "floating_pill_enabled": true,
            "floating_pill_x": 40,
            "floating_pill_y": 300,
            "registry_url": "https://example.com/index.json",
            "sponsorblock_categories": ["sponsor"],
            "disabled_plugins": ["old-plugin"]
        }"#;
        let upgraded: UserSettings = serde_json::from_str(legacy).unwrap();
        assert!(!upgraded.ryd_enabled);
        assert!(upgraded.floating_pill_enabled);
        assert!(!upgraded.developer_mode);
        assert!(!upgraded.loopback_proxy_enabled);
        assert_eq!(upgraded.language, "auto");
        assert_eq!(upgraded.disabled_plugins, vec!["old-plugin"]);
    }
}
