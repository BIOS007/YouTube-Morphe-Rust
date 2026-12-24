//! Return YouTube Dislike (RYD) API client & vote parser.
//! Route and JSON field names verified from `ReturnYouTubeDislikeRoutes.java`
//! and `RYDVoteData.java` (`classes15.dex`) in `RE_NOTES.md`.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use reqwest::Client;
use serde::{Deserialize, Serialize};

use crate::config::AppConfig;
use crate::error::CoreError;

const RATE_LIMIT_BACKOFF_SECS: u64 = 600; // 10 minutes on HTTP 429
const FAILURE_BACKOFF_SECS: u64 = 120; // 2 minutes on transient failure

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RydVotes {
    pub video_id: String,
    pub view_count: u64,
    pub likes: u64,
    pub dislikes: u64,
    pub raw_likes: Option<u64>,
    pub raw_dislikes: Option<u64>,
    pub like_ratio: f32,
}

#[derive(Debug, Deserialize)]
struct RawRydVotes {
    id: String,
    #[serde(rename = "viewCount")]
    view_count: i64,
    likes: i64,
    dislikes: i64,
    #[serde(rename = "rawLikes")]
    raw_likes: Option<i64>,
    #[serde(rename = "rawDislikes")]
    raw_dislikes: Option<i64>,
}

/// Pure parser matching `RYDVoteData` validation (rejects negative counts).
pub fn parse_ryd_votes_json(body: &str) -> Result<RydVotes, CoreError> {
    let raw: RawRydVotes = serde_json::from_str(body)?;
    if raw.view_count < 0 || raw.likes < 0 || raw.dislikes < 0 {
        return Err(CoreError::Parse("negative count in RYD response".into()));
    }
    let likes = raw.likes as u64;
    let dislikes = raw.dislikes as u64;
    let total = (likes + dislikes) as f32;
    let like_ratio = if total > 0.0 { likes as f32 / total } else { 0.0 };

    Ok(RydVotes {
        video_id: raw.id,
        view_count: raw.view_count as u64,
        likes,
        dislikes,
        raw_likes: raw.raw_likes.filter(|v| *v >= 0).map(|v| v as u64),
        raw_dislikes: raw.raw_dislikes.filter(|v| *v >= 0).map(|v| v as u64),
        like_ratio,
    })
}

#[derive(Debug, Clone)]
pub struct RydClient {
    base_url: String,
    http: Client,
    backoff_until: Arc<Mutex<Option<Instant>>>,
}

impl RydClient {
    pub fn new(config: &AppConfig) -> Result<Self, CoreError> {
        let http = Client::builder()
            .timeout(Duration::from_millis(config.http_timeout_ms))
            .connect_timeout(Duration::from_millis(config.connect_timeout_ms))
            .build()?;
        Ok(Self::with_client(config, http))
    }

    pub fn with_client(config: &AppConfig, http: Client) -> Self {
        Self {
            base_url: config.ryd_base_url.trim_end_matches('/').to_string(),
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

    pub async fn get_votes(&self, video_id: &str) -> Result<RydVotes, CoreError> {
        let trimmed = video_id.trim();
        if trimmed.is_empty() {
            return Err(CoreError::InvalidInput("video_id is empty".into()));
        }
        if self.is_in_backoff() {
            return Err(CoreError::HttpStatus {
                status: 429,
                message: "RYD API rate-limit backoff active".into(),
            });
        }
        let url = format!("{}/votes?videoId={}", self.base_url, urlencoding::encode(trimmed));
        let resp = match self.http.get(&url).send().await {
            Ok(r) => r,
            Err(e) => {
                self.set_backoff(FAILURE_BACKOFF_SECS);
                return Err(CoreError::Network(e.to_string()));
            }
        };
        let status = resp.status();
        let text = match resp.text().await {
            Ok(t) => t,
            Err(e) => {
                self.set_backoff(FAILURE_BACKOFF_SECS);
                return Err(CoreError::Network(e.to_string()));
            }
        };
        if status.as_u16() == 429 {
            self.set_backoff(RATE_LIMIT_BACKOFF_SECS);
            return Err(CoreError::HttpStatus {
                status: 429,
                message: "RYD rate limited (10m cooldown)".into(),
            });
        }
        if !status.is_success() {
            if status.as_u16() != 401 && status.as_u16() != 404 {
                self.set_backoff(FAILURE_BACKOFF_SECS);
            }
            return Err(CoreError::HttpStatus {
                status: status.as_u16(),
                message: text,
            });
        }
        parse_ryd_votes_json(&text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ryd_votes_and_rejects_negative() {
        let valid = r#"{"id":"abc","viewCount":1000,"likes":80,"dislikes":20,"rawLikes":5,"rawDislikes":1}"#;
        let parsed = parse_ryd_votes_json(valid).unwrap();
        assert_eq!(parsed.video_id, "abc");
        assert_eq!(parsed.likes, 80);
        assert_eq!(parsed.dislikes, 20);
        assert!((parsed.like_ratio - 0.8).abs() < 0.001);

        let negative = r#"{"id":"abc","viewCount":1000,"likes":-1,"dislikes":20}"#;
        assert!(parse_ryd_votes_json(negative).is_err());

        let client = RydClient::new(&AppConfig::default()).unwrap();
        assert!(!client.is_in_backoff());
        client.set_backoff(60);
        assert!(client.is_in_backoff());
    }
}
