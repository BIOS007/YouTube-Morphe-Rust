//! DeArrow API client (privacy-preserving SHA-256 4-hex prefix branding lookup).
//! Protocol verified from `DeArrowBrandingRequest.java` and `DeArrowPatch.java`
//! (`classes14.dex`, v21.35.448).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::AppConfig;
use crate::error::CoreError;

pub const DEARROW_THUMBNAIL_BASE_URL: &str = "https://dearrow-thumb.ajay.app/api/v1/getThumbnail";
const FAILURE_BACKOFF_SECS: u64 = 300;
const MAX_CACHE_ENTRIES: usize = 500;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeArrowBranding {
    pub video_id: String,
    pub title: Option<String>,
    pub thumbnail_url: Option<String>,
    pub original_title_kept: bool,
}

/// Pure FIPS 180-4 SHA-256 implementation returning the 32-byte digest.
pub fn sha256(input: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut padded = input.to_vec();
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
        let mut f = h[5];
        let mut g = h[6];
        let mut hh = h[7];

        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// Computes the 4-lowercase-hex-character SHA-256 prefix required by DeArrow `/api/branding/{prefix}`.
pub fn dearrow_hash_prefix(video_id: &str) -> String {
    let digest = sha256(video_id.as_bytes());
    format!("{:02x}{:02x}", digest[0], digest[1])
}

/// Builds the official DeArrow cached frame thumbnail URL.
pub fn build_dearrow_thumbnail_url(video_id: &str, timestamp_secs: f64) -> String {
    format!(
        "{DEARROW_THUMBNAIL_BASE_URL}?videoID={}&time={:.3}&officialTime=true",
        urlencoding::encode(video_id),
        timestamp_secs.max(0.0)
    )
}

fn clean_dearrow_title(raw: &str) -> String {
    raw.split_whitespace()
        .map(|w| w.strip_prefix('>').unwrap_or(w))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Pure parser for DeArrow `/api/branding/{prefix}` or `/api/branding?videoID=...` responses.
pub fn parse_dearrow_branding_json(
    body: &str,
    video_id: &str,
) -> Result<Option<DeArrowBranding>, CoreError> {
    let root: Value = serde_json::from_str(body)?;
    let entry = root
        .get(video_id)
        .filter(|v| v.is_object())
        .or_else(|| {
            if root.get("titles").is_some() || root.get("thumbnails").is_some() {
                Some(&root)
            } else {
                None
            }
        });
    let Some(entry) = entry else {
        return Ok(None);
    };

    let mut title: Option<String> = None;
    let mut original_title_kept = false;

    if let Some(titles) = entry.get("titles").and_then(Value::as_array) {
        if let Some(best) = titles.iter().find(|t| {
            let locked = t.get("locked").and_then(Value::as_bool).unwrap_or(false);
            let votes = t.get("votes").and_then(Value::as_i64).unwrap_or(0);
            locked || votes >= 0
        }) {
            let is_original = best
                .get("original")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if is_original {
                original_title_kept = true;
            } else if let Some(raw_t) = best.get("title").and_then(Value::as_str) {
                let cleaned = clean_dearrow_title(raw_t.trim());
                if !cleaned.is_empty() {
                    title = Some(cleaned);
                }
            }
        }
    }

    let mut thumbnail_url: Option<String> = None;
    if let Some(thumbs) = entry.get("thumbnails").and_then(Value::as_array) {
        if let Some(best) = thumbs.iter().find(|t| {
            let locked = t.get("locked").and_then(Value::as_bool).unwrap_or(false);
            let votes = t.get("votes").and_then(Value::as_i64).unwrap_or(0);
            locked || votes >= 0
        }) {
            let is_original = best
                .get("original")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if !is_original {
                if let Some(ts) = best.get("timestamp").and_then(Value::as_f64) {
                    thumbnail_url = Some(build_dearrow_thumbnail_url(video_id, ts));
                }
            }
        }
    }

    if title.is_none() && thumbnail_url.is_none() && !original_title_kept {
        return Ok(None);
    }

    Ok(Some(DeArrowBranding {
        video_id: video_id.to_string(),
        title,
        thumbnail_url,
        original_title_kept,
    }))
}

#[derive(Debug, Clone)]
pub struct DeArrowClient {
    base_url: String,
    http: Client,
    cache: Arc<Mutex<HashMap<String, Option<DeArrowBranding>>>>,
    backoff_until: Arc<Mutex<Option<Instant>>>,
}

impl DeArrowClient {
    pub fn new(config: &AppConfig) -> Result<Self, CoreError> {
        let http = Client::builder()
            .timeout(Duration::from_millis(config.http_timeout_ms.min(5_000)))
            .connect_timeout(Duration::from_millis(config.connect_timeout_ms.min(4_000)))
            .build()?;
        Ok(Self::with_client(config, http))
    }

    pub fn with_client(config: &AppConfig, http: Client) -> Self {
        Self {
            base_url: config.sponsorblock_base_url.trim_end_matches('/').to_string(),
            http,
            cache: Arc::new(Mutex::new(HashMap::new())),
            backoff_until: Arc::new(Mutex::new(None)),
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

    pub async fn get_branding(
        &self,
        video_id: &str,
    ) -> Result<Option<DeArrowBranding>, CoreError> {
        let trimmed = video_id.trim();
        if trimmed.is_empty() {
            return Err(CoreError::InvalidInput("video_id is empty".into()));
        }

        if let Ok(guard) = self.cache.lock() {
            if let Some(cached) = guard.get(trimmed) {
                return Ok(cached.clone());
            }
        }

        if let Ok(guard) = self.backoff_until.lock() {
            if let Some(until) = *guard {
                if Instant::now() < until {
                    return Ok(None);
                }
            }
        }

        let prefix = dearrow_hash_prefix(trimmed);
        let url = format!("{}/api/branding/{prefix}", self.base_url);
        let resp = match self.http.get(&url).send().await {
            Ok(r) => r,
            Err(e) => {
                if let Ok(mut b) = self.backoff_until.lock() {
                    *b = Some(Instant::now() + Duration::from_secs(FAILURE_BACKOFF_SECS));
                }
                return Err(CoreError::Network(e.to_string()));
            }
        };

        let status = resp.status();
        if status.as_u16() == 404 {
            self.store_cache(trimmed, None);
            return Ok(None);
        }
        let text = resp.text().await?;
        if !status.is_success() {
            if status.as_u16() == 429 || status.is_server_error() {
                if let Ok(mut b) = self.backoff_until.lock() {
                    *b = Some(Instant::now() + Duration::from_secs(FAILURE_BACKOFF_SECS));
                }
            }
            return Err(CoreError::HttpStatus {
                status: status.as_u16(),
                message: text,
            });
        }

        let parsed = parse_dearrow_branding_json(&text, trimmed)?;
        self.store_cache(trimmed, parsed.clone());
        Ok(parsed)
    }

    fn store_cache(&self, video_id: &str, val: Option<DeArrowBranding>) {
        if let Ok(mut guard) = self.cache.lock() {
            if guard.len() >= MAX_CACHE_ENTRIES {
                guard.clear();
            }
            guard.insert(video_id.to_string(), val);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_nist_and_dearrow_prefix() {
        let abc = sha256(b"abc");
        let hex: String = abc.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(dearrow_hash_prefix("abc"), "ba78");
        assert_eq!(dearrow_hash_prefix("dQw4w9WgXcQ").len(), 4);
    }

    #[test]
    fn parses_dearrow_prefix_map_and_cleans_escape_markers() {
        let json = r#"{
            "dQw4w9WgXcQ": {
                "titles": [
                    {"title": "Downvoted", "votes": -3, "locked": false, "original": false},
                    {"title": "Rick Astley - >Never Gonna Give You Up", "votes": 12, "locked": false, "original": false}
                ],
                "thumbnails": [
                    {"timestamp": 42.5, "votes": 5, "locked": false, "original": false}
                ]
            }
        }"#;
        let branding = parse_dearrow_branding_json(json, "dQw4w9WgXcQ")
            .unwrap()
            .unwrap();
        assert_eq!(
            branding.title.as_deref(),
            Some("Rick Astley - Never Gonna Give You Up")
        );
        assert!(!branding.original_title_kept);
        assert!(branding
            .thumbnail_url
            .as_deref()
            .unwrap()
            .contains("videoID=dQw4w9WgXcQ&time=42.500&officialTime=true"));

        let orig_json = r#"{
            "abc12345678": {
                "titles": [{"title": "", "votes": 1, "locked": false, "original": true}],
                "thumbnails": [{"votes": 1, "locked": false, "original": true}]
            }
        }"#;
        let orig = parse_dearrow_branding_json(orig_json, "abc12345678")
            .unwrap()
            .unwrap();
        assert!(orig.original_title_kept);
        assert!(orig.title.is_none());
        assert!(orig.thumbnail_url.is_none());
    }
}
