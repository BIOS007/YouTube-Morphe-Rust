//! SponsorBlock API client & pure skip state machine.
//! Route and JSON field names verified from `SBRoutes.java` and `SBRequester.java`
//! (`classes15.dex`) in `RE_NOTES.md`.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use reqwest::Client;
use serde::{Deserialize, Serialize};

use crate::config::AppConfig;
use crate::error::CoreError;

const SB_RATE_LIMIT_BACKOFF_SECS: u64 = 300;
const SB_FAILURE_BACKOFF_SECS: u64 = 60;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SponsorSegment {
    pub uuid: String,
    pub category: String,
    pub action_type: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub locked: bool,
    pub votes: i32,
}

fn default_action_type() -> String {
    "skip".to_string()
}

#[derive(Debug, Deserialize)]
struct RawSponsorSegment {
    #[serde(rename = "UUID")]
    uuid: String,
    category: String,
    #[serde(rename = "actionType", default = "default_action_type")]
    action_type: String,
    segment: [f64; 2],
    #[serde(default)]
    locked: i32,
    #[serde(default)]
    votes: i32,
}

/// Pure parser matching `SBRequester.getSegments` (`classes15.dex`).
pub fn parse_segments_json(body: &str) -> Result<Vec<SponsorSegment>, CoreError> {
    let raw: Vec<RawSponsorSegment> = serde_json::from_str(body)?;
    let mut out = Vec::with_capacity(raw.len());
    for item in raw {
        let start = (item.segment[0].max(0.0) * 1000.0) as u64;
        let end = (item.segment[1].max(0.0) * 1000.0) as u64;
        if end < start {
            continue;
        }
        let action_type = {
            let t = item.action_type.trim();
            if t.is_empty() {
                "skip".to_string()
            } else {
                t.to_string()
            }
        };
        out.push(SponsorSegment {
            uuid: item.uuid,
            category: item.category,
            action_type,
            start_ms: start,
            end_ms: end,
            locked: item.locked == 1,
            votes: item.votes,
        });
    }
    out.sort_by_key(|s| s.start_ms);
    Ok(out)
}

/// Returns the segment target `end_ms` if `position_ms` is currently inside a skippable segment.
pub fn find_skip_target_ms(segments: &[SponsorSegment], position_ms: u64) -> Option<SponsorSegment> {
    segments
        .iter()
        .find(|s| {
            s.action_type == "skip"
                && position_ms >= s.start_ms
                && position_ms < s.end_ms
                && s.end_ms > s.start_ms
        })
        .cloned()
}

#[derive(Debug, Clone)]
pub struct SponsorBlockClient {
    base_url: String,
    http: Client,
    backoff_until: Arc<Mutex<Option<Instant>>>,
}

pub const ALL_SPONSOR_CATEGORIES: &[&str] = &[
    "sponsor",
    "selfpromo",
    "interaction",
    "poi_highlight",
    "intro",
    "outro",
    "preview",
    "hook",
    "filler",
    "music_offtopic",
    "chapter",
];

fn build_segments_url_with_actions(
    base_url: &str,
    video_id: &str,
    categories: &[&str],
    action_types: &[&str],
) -> Result<Option<String>, CoreError> {
    let trimmed = video_id.trim();
    if trimmed.is_empty() {
        return Err(CoreError::InvalidInput("video_id is empty".into()));
    }
    let effective: Vec<&str> = categories
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    if effective.is_empty() {
        return Ok(None);
    }
    let effective_actions: Vec<&str> = action_types
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    let actions = if effective_actions.is_empty() {
        vec!["skip"]
    } else {
        effective_actions
    };
    let cats_json = serde_json::to_string(&effective)?;
    let actions_json = serde_json::to_string(&actions)?;
    Ok(Some(format!(
        "{}/api/skipSegments?videoID={}&categories={}&actionTypes={}",
        base_url.trim_end_matches('/'),
        urlencoding::encode(trimmed),
        urlencoding::encode(&cats_json),
        urlencoding::encode(&actions_json),
    )))
}

fn build_skip_segments_url(
    base_url: &str,
    video_id: &str,
    categories: &[&str],
) -> Result<Option<String>, CoreError> {
    build_segments_url_with_actions(base_url, video_id, categories, &["skip"])
}

impl SponsorBlockClient {
    pub fn new(config: &AppConfig) -> Result<Self, CoreError> {
        let http = Client::builder()
            .timeout(Duration::from_millis(config.http_timeout_ms))
            .connect_timeout(Duration::from_millis(config.connect_timeout_ms))
            .build()?;
        Ok(Self::with_client(config, http))
    }

    pub fn with_client(config: &AppConfig, http: Client) -> Self {
        Self {
            base_url: config.sponsorblock_base_url.trim_end_matches('/').to_string(),
            http,
            backoff_until: Arc::new(Mutex::new(None)),
        }
    }

    fn set_backoff(&self, secs: u64) {
        if let Ok(mut guard) = self.backoff_until.lock() {
            *guard = Some(Instant::now() + Duration::from_secs(secs));
        }
    }

    pub fn is_in_backoff(&self) -> bool {
        self.backoff_until
            .lock()
            .ok()
            .and_then(|g| *g)
            .map(|until| Instant::now() < until)
            .unwrap_or(false)
    }

    async fn fetch_segments_url(&self, url: &str) -> Result<Vec<SponsorSegment>, CoreError> {
        if self.is_in_backoff() {
            return Err(CoreError::HttpStatus {
                status: 429,
                message: "SponsorBlock API backoff active".into(),
            });
        }
        let resp = match self.http.get(url).send().await {
            Ok(r) => r,
            Err(e) => {
                self.set_backoff(SB_FAILURE_BACKOFF_SECS);
                return Err(CoreError::Network(e.to_string()));
            }
        };
        let status = resp.status();
        if status.as_u16() == 404 {
            return Ok(Vec::new());
        }
        let text = match resp.text().await {
            Ok(t) => t,
            Err(e) => {
                self.set_backoff(SB_FAILURE_BACKOFF_SECS);
                return Err(CoreError::Network(e.to_string()));
            }
        };
        if status.as_u16() == 429 {
            self.set_backoff(SB_RATE_LIMIT_BACKOFF_SECS);
            return Err(CoreError::HttpStatus {
                status: 429,
                message: "SponsorBlock rate limited (5m cooldown)".into(),
            });
        }
        if !status.is_success() {
            if status.is_server_error() {
                self.set_backoff(SB_FAILURE_BACKOFF_SECS);
            }
            return Err(CoreError::HttpStatus {
                status: status.as_u16(),
                message: text,
            });
        }
        parse_segments_json(&text)
    }

    pub async fn get_segments(
        &self,
        video_id: &str,
        categories: &[&str],
    ) -> Result<Vec<SponsorSegment>, CoreError> {
        let Some(url) = build_skip_segments_url(&self.base_url, video_id, categories)? else {
            return Ok(Vec::new());
        };
        self.fetch_segments_url(&url).await
    }

    pub async fn get_segments_with_actions(
        &self,
        video_id: &str,
        categories: &[&str],
        action_types: &[&str],
    ) -> Result<Vec<SponsorSegment>, CoreError> {
        let Some(url) =
            build_segments_url_with_actions(&self.base_url, video_id, categories, action_types)?
        else {
            return Ok(Vec::new());
        };
        self.fetch_segments_url(&url).await
    }

    pub async fn get_segments_for_categories(
        &self,
        video_id: &str,
        categories: &[String],
    ) -> Result<Vec<SponsorSegment>, CoreError> {
        let refs: Vec<&str> = categories
            .iter()
            .map(String::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        self.get_segments(video_id, &refs).await
    }

    pub async fn get_segments_for_categories_and_actions(
        &self,
        video_id: &str,
        categories: &[String],
        action_types: &[String],
    ) -> Result<Vec<SponsorSegment>, CoreError> {
        let cat_refs: Vec<&str> = categories
            .iter()
            .map(String::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        let act_refs: Vec<&str> = action_types
            .iter()
            .map(String::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        self.get_segments_with_actions(video_id, &cat_refs, &act_refs)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_segments_and_finds_skip_target() {
        let json = r#"[
            {"UUID":"seg-2","category":"outro","segment":[90.5,100.0],"locked":0,"votes":3},
            {"UUID":"seg-1","category":"sponsor","segment":[10.25,25.75],"locked":1,"votes":12}
        ]"#;
        let segs = parse_segments_json(json).unwrap();
        assert_eq!(segs.len(), 2);
        assert_eq!(segs[0].uuid, "seg-1");
        assert!(segs[0].locked);
        assert_eq!(segs[0].start_ms, 10_250);
        assert_eq!(segs[0].end_ms, 25_750);

        let hit = find_skip_target_ms(&segs, 15_000).unwrap();
        assert_eq!(hit.uuid, "seg-1");
        assert!(find_skip_target_ms(&segs, 30_000).is_none());
    }

    #[test]
    fn empty_categories_returns_none_and_requests_skip_action_only() {
        assert_eq!(
            build_skip_segments_url("https://sponsor.ajay.app", "abc123", &[]).unwrap(),
            None
        );
        assert_eq!(
            build_skip_segments_url("https://sponsor.ajay.app", "abc123", &["", "  "]).unwrap(),
            None
        );
        let url = build_skip_segments_url(
            "https://sponsor.ajay.app/",
            "abc123",
            &["sponsor", "intro"],
        )
        .unwrap()
        .unwrap();
        assert!(url.contains("actionTypes=%5B%22skip%22%5D"));
        assert!(!url.contains("poi"));
        assert!(!url.contains("chapter"));
    }

    #[test]
    fn non_skip_action_types_are_parsed_and_never_auto_skipped() {
        let json = r#"[
            {"UUID":"hl-1","category":"poi_highlight","actionType":"poi","segment":[42.0,42.0],"locked":0,"votes":5},
            {"UUID":"mute-1","category":"music_offtopic","actionType":"mute","segment":[10.0,20.0],"locked":0,"votes":2},
            {"UUID":"skip-1","category":"sponsor","actionType":"skip","segment":[30.0,40.0],"locked":1,"votes":9}
        ]"#;
        let segs = parse_segments_json(json).unwrap();
        assert_eq!(segs.len(), 3);
        assert_eq!(segs[0].action_type, "mute");
        assert!(find_skip_target_ms(&segs, 15_000).is_none());
        assert_eq!(find_skip_target_ms(&segs, 35_000).unwrap().uuid, "skip-1");
        assert!(find_skip_target_ms(&segs, 42_000).is_none());

        let url = build_segments_url_with_actions(
            "https://sponsor.ajay.app/",
            "abc123",
            &["sponsor", "poi_highlight"],
            &["skip", "poi", "mute"],
        )
        .unwrap()
        .unwrap();
        assert!(url.contains("skip"));
        assert!(url.contains("poi"));
        assert!(url.contains("mute"));
    }

    #[tokio::test]
    async fn get_segments_with_empty_categories_returns_empty_without_network() {
        let client = SponsorBlockClient::new(&AppConfig::default()).unwrap();
        let segs = client.get_segments("abc123", &[]).await.unwrap();
        assert!(segs.is_empty());
        let segs2 = client
            .get_segments_for_categories("abc123", &["   ".to_string()])
            .await
            .unwrap();
        assert!(segs2.is_empty());
    }
}
