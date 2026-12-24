//! Extensible Response / Metadata Filter Pipeline (`ytforge-core`).
//!
//! Designed so future InnerTube JSON/Protobuf response filters or local loopback
//! proxy stages can plug in behind a Developer Mode toggle without changing JNI
//! or Java bridge signatures. Every stage fails open.

use serde::{Deserialize, Serialize};

use crate::integrations::dearrow::DeArrowBranding;
use crate::integrations::ryd::RydVotes;
use crate::integrations::sponsorblock::SponsorSegment;

/// Compact per-video enrichment payload shared across fetcher, filter pipeline, and JNI batch API.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EnrichedVideo {
    pub video_id: String,
    pub cache_hits: Vec<String>,
    pub dearrow: Option<DeArrowBranding>,
    pub ryd: Option<RydVotes>,
    pub sponsorblock: Vec<SponsorSegment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filter_tags: Vec<String>,
    pub errors: Vec<String>,
}

impl EnrichedVideo {
    pub fn empty(video_id: String) -> Self {
        Self {
            video_id,
            cache_hits: Vec::new(),
            dearrow: None,
            ryd: None,
            sponsorblock: Vec::new(),
            filter_tags: Vec::new(),
            errors: Vec::new(),
        }
    }
}

/// Extensible filter stage operating on enriched video metadata (or future InnerTube payloads).
pub trait MetadataFilter: Send + Sync {
    fn id(&self) -> &'static str;
    fn apply(&self, item: &mut EnrichedVideo);
}

/// Ordered pipeline of `MetadataFilter` stages.
#[derive(Default)]
pub struct FilterPipeline {
    filters: Vec<Box<dyn MetadataFilter>>,
}

impl FilterPipeline {
    pub fn new() -> Self {
        Self {
            filters: Vec::new(),
        }
    }

    pub fn with_defaults() -> Self {
        let mut p = Self::new();
        p.register(Box::new(SanitizeMetadataFilter));
        p
    }

    pub fn register(&mut self, filter: Box<dyn MetadataFilter>) {
        self.filters.push(filter);
    }

    pub fn len(&self) -> usize {
        self.filters.len()
    }

    pub fn is_empty(&self) -> bool {
        self.filters.is_empty()
    }

    pub fn apply_all(&self, item: &mut EnrichedVideo) {
        for f in &self.filters {
            f.apply(item);
        }
    }
}

/// Built-in lightweight filter: normalizes whitespace in DeArrow titles and removes
/// invalid zero-duration skip segments while preserving valid POI highlights.
pub struct SanitizeMetadataFilter;

impl MetadataFilter for SanitizeMetadataFilter {
    fn id(&self) -> &'static str {
        "sanitize-metadata"
    }

    fn apply(&self, item: &mut EnrichedVideo) {
        let mut touched = false;
        if let Some(da) = item.dearrow.as_mut() {
            if let Some(t) = da.title.as_mut() {
                let cleaned = t.split_whitespace().collect::<Vec<_>>().join(" ");
                if cleaned.is_empty() {
                    da.title = None;
                    touched = true;
                } else if *t != cleaned {
                    *t = cleaned;
                    touched = true;
                }
            }
        }
        let before = item.sponsorblock.len();
        item.sponsorblock.retain(|s| {
            if s.action_type == "skip" || s.action_type == "mute" {
                s.end_ms > s.start_ms
            } else {
                true
            }
        });
        if item.sponsorblock.len() != before {
            touched = true;
        }
        if touched && !item.filter_tags.iter().any(|t| t == self.id()) {
            item.filter_tags.push(self.id().to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_filter_cleans_titles_and_drops_empty_skip_segments() {
        let mut item = EnrichedVideo::empty("abc123".into());
        item.dearrow = Some(DeArrowBranding {
            video_id: "abc123".into(),
            title: Some("  Clean   Title \n Here  ".into()),
            thumbnail_url: None,
            original_title_kept: false,
        });
        item.sponsorblock = vec![
            SponsorSegment {
                uuid: "bad-skip".into(),
                category: "sponsor".into(),
                action_type: "skip".into(),
                start_ms: 5000,
                end_ms: 5000,
                locked: false,
                votes: 1,
            },
            SponsorSegment {
                uuid: "good-poi".into(),
                category: "poi_highlight".into(),
                action_type: "poi".into(),
                start_ms: 12000,
                end_ms: 12000,
                locked: false,
                votes: 4,
            },
        ];

        let pipeline = FilterPipeline::with_defaults();
        pipeline.apply_all(&mut item);

        assert_eq!(
            item.dearrow.as_ref().unwrap().title.as_deref(),
            Some("Clean Title Here")
        );
        assert_eq!(item.sponsorblock.len(), 1);
        assert_eq!(item.sponsorblock[0].uuid, "good-poi");
        assert_eq!(item.filter_tags, vec!["sanitize-metadata"]);
    }
}
