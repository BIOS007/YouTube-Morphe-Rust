//! Unified async video metadata fetcher with shared HTTP connection pooling,
//! SQLite TTL caching, in-flight request deduplication (coalescing), per-source
//! timeouts, 429 backoff, and extensible `FilterPipeline` integration.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use reqwest::Client;
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

use crate::cache::CacheStore;
use crate::config::{
    AppConfig, UserSettings, DEFAULT_DEARROW_TTL_SECS, DEFAULT_RYD_TTL_SECS,
    DEFAULT_SPONSORBLOCK_TTL_SECS,
};
use crate::error::CoreError;
use crate::integrations::dearrow::{DeArrowBranding, DeArrowClient};
use crate::integrations::ryd::{RydClient, RydVotes};
use crate::integrations::sponsorblock::{SponsorBlockClient, SponsorSegment};
use crate::pipeline::{EnrichedVideo, FilterPipeline};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchEnrichResponse {
    pub items: Vec<EnrichedVideo>,
    pub deduplicated_count: usize,
    pub cache_hit_videos: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FetcherMetrics {
    pub total_requests: u64,
    pub coalesced_hits: u64,
    pub cache_hit_videos: u64,
    pub network_fetches: u64,
    pub avg_latency_ms: u64,
}

#[derive(Default)]
struct FetcherMetricsInner {
    total_requests: AtomicU64,
    coalesced_hits: AtomicU64,
    cache_hit_videos: AtomicU64,
    network_fetches: AtomicU64,
    total_latency_ms: AtomicU64,
    latency_samples: AtomicU64,
}

impl FetcherMetricsInner {
    fn snapshot(&self) -> FetcherMetrics {
        let total_latency = self.total_latency_ms.load(Ordering::Relaxed);
        let samples = self.latency_samples.load(Ordering::Relaxed);
        FetcherMetrics {
            total_requests: self.total_requests.load(Ordering::Relaxed),
            coalesced_hits: self.coalesced_hits.load(Ordering::Relaxed),
            cache_hit_videos: self.cache_hit_videos.load(Ordering::Relaxed),
            network_fetches: self.network_fetches.load(Ordering::Relaxed),
            avg_latency_ms: if samples > 0 {
                total_latency / samples
            } else {
                0
            },
        }
    }

    fn record_latency_ms(&self, ms: u64) {
        self.total_latency_ms.fetch_add(ms, Ordering::Relaxed);
        self.latency_samples.fetch_add(1, Ordering::Relaxed);
    }
}

type InflightMap = HashMap<String, broadcast::Sender<Arc<EnrichedVideo>>>;

#[derive(Clone)]
pub struct UnifiedFetcher {
    config: AppConfig,
    cache: Arc<CacheStore>,
    dearrow: DeArrowClient,
    ryd: RydClient,
    sponsorblock: SponsorBlockClient,
    pipeline: Arc<FilterPipeline>,
    inflight: Arc<Mutex<InflightMap>>,
    metrics: Arc<FetcherMetricsInner>,
}

impl UnifiedFetcher {
    pub fn new(config: AppConfig, cache: Arc<CacheStore>) -> Result<Self, CoreError> {
        let http = Client::builder()
            .timeout(Duration::from_millis(config.http_timeout_ms))
            .connect_timeout(Duration::from_millis(config.connect_timeout_ms))
            .pool_max_idle_per_host(8)
            .pool_idle_timeout(Duration::from_secs(90))
            .tcp_keepalive(Duration::from_secs(30))
            .tcp_nodelay(true)
            .build()?;
        let dearrow = DeArrowClient::with_client(&config, http.clone());
        let ryd = RydClient::with_client(&config, http.clone());
        let sponsorblock = SponsorBlockClient::with_client(&config, http);
        Ok(Self {
            config,
            cache,
            dearrow,
            ryd,
            sponsorblock,
            pipeline: Arc::new(FilterPipeline::with_defaults()),
            inflight: Arc::new(Mutex::new(HashMap::new())),
            metrics: Arc::new(FetcherMetricsInner::default()),
        })
    }

    pub fn metrics(&self) -> FetcherMetrics {
        self.metrics.snapshot()
    }

    pub fn with_pipeline(mut self, pipeline: FilterPipeline) -> Self {
        self.pipeline = Arc::new(pipeline);
        self
    }

    pub fn is_ryd_in_backoff(&self) -> bool {
        self.ryd.is_in_backoff()
    }

    pub fn is_sponsorblock_in_backoff(&self) -> bool {
        self.sponsorblock.is_in_backoff()
    }

    pub fn is_dearrow_in_backoff(&self) -> bool {
        self.dearrow.is_in_backoff()
    }

    fn inflight_key(video_id: &str, settings: &UserSettings) -> String {
        format!(
            "{video_id}|{}|{}|{}|{}|{}",
            settings.dearrow_enabled as u8,
            settings.ryd_enabled as u8,
            settings.sponsorblock_enabled as u8,
            settings.filter_pipeline_enabled as u8,
            settings.sponsorblock_categories.join(",")
        )
    }

    /// Enriches a single video concurrently across DeArrow, RYD, and SponsorBlock
    /// with SQLite TTL caching, per-source timeouts, and in-flight coalescing.
    pub async fn enrich_one(&self, video_id: &str, settings: &UserSettings) -> EnrichedVideo {
        let trimmed = video_id.trim();
        if trimmed.is_empty() {
            let mut empty = EnrichedVideo::empty(String::new());
            empty.errors.push("Video ID is empty".into());
            return empty;
        }

        let started = Instant::now();
        self.metrics.total_requests.fetch_add(1, Ordering::Relaxed);
        let coalesce_key = Self::inflight_key(trimmed, settings);

        // Check if an identical request is already in-flight; subscribe if so.
        let mut maybe_rx: Option<broadcast::Receiver<Arc<EnrichedVideo>>> = None;
        let mut leader_tx: Option<broadcast::Sender<Arc<EnrichedVideo>>> = None;
        if let Ok(mut map) = self.inflight.lock() {
            if let Some(existing) = map.get(&coalesce_key) {
                maybe_rx = Some(existing.subscribe());
            } else {
                let (tx, _rx) = broadcast::channel(4);
                map.insert(coalesce_key.clone(), tx.clone());
                leader_tx = Some(tx);
            }
        }

        if let Some(mut rx) = maybe_rx {
            if let Ok(shared) = rx.recv().await {
                self.metrics.coalesced_hits.fetch_add(1, Ordering::Relaxed);
                self.metrics
                    .record_latency_ms(started.elapsed().as_millis() as u64);
                return (*shared).clone();
            }
            // Leader dropped without result; fall through to compute directly (fail-open).
        }

        let result = self.fetch_uncached_or_cached(trimmed, settings).await;
        if !result.cache_hits.is_empty() {
            self.metrics.cache_hit_videos.fetch_add(1, Ordering::Relaxed);
        }
        self.metrics
            .record_latency_ms(started.elapsed().as_millis() as u64);
        let arc_result = Arc::new(result.clone());

        if let Ok(mut map) = self.inflight.lock() {
            map.remove(&coalesce_key);
        }
        if let Some(tx) = leader_tx {
            let _ = tx.send(arc_result);
        }

        result
    }

    /// Enriches a batch of video IDs concurrently in one coarse-grained operation:
    /// deduplicates duplicate IDs, caps batch size, coalesces in-flight calls, and
    /// preserves the caller's original deduplicated order.
    pub async fn enrich_batch(
        &self,
        video_ids: &[String],
        settings: &UserSettings,
    ) -> BatchEnrichResponse {
        let cap = self.config.max_batch_size.max(1);
        let mut unique_ids = Vec::new();
        let mut seen = HashSet::new();
        let mut deduplicated_count = 0usize;

        for raw in video_ids {
            let id = raw.trim();
            if id.is_empty() {
                continue;
            }
            if seen.insert(id.to_string()) {
                if unique_ids.len() < cap {
                    unique_ids.push(id.to_string());
                }
            } else {
                deduplicated_count += 1;
            }
        }

        let mut items = Vec::with_capacity(unique_ids.len());
        let mut results_by_id: HashMap<String, EnrichedVideo> =
            HashMap::with_capacity(unique_ids.len());
        let mut join_set = tokio::task::JoinSet::new();
        for id in &unique_ids {
            let this = self.clone();
            let id_owned = id.clone();
            let settings_owned = settings.clone();
            join_set.spawn(async move { this.enrich_one(&id_owned, &settings_owned).await });
        }
        while let Some(joined) = join_set.join_next().await {
            if let Ok(res) = joined {
                results_by_id.insert(res.video_id.clone(), res);
            }
        }

        let mut cache_hit_videos = 0usize;
        for id in unique_ids {
            if let Some(item) = results_by_id.remove(&id) {
                if !item.cache_hits.is_empty() {
                    cache_hit_videos += 1;
                }
                items.push(item);
            }
        }

        BatchEnrichResponse {
            items,
            deduplicated_count,
            cache_hit_videos,
        }
    }

    async fn fetch_uncached_or_cached(
        &self,
        video_id: &str,
        settings: &UserSettings,
    ) -> EnrichedVideo {
        let mut out = EnrichedVideo::empty(video_id.to_string());

        let video_id_da = video_id.to_string();
        let cache_da = Arc::clone(&self.cache);
        let client_da = self.dearrow.clone();
        let timeout_da = Duration::from_millis(self.config.dearrow_timeout_ms);
        let enabled_da = settings.dearrow_enabled;
        let metrics_da = Arc::clone(&self.metrics);
        let da_handle = tokio::spawn(async move {
            if !enabled_da {
                return (false, None, None);
            }
            if let Ok(Some(val)) =
                cache_da.get_json::<Option<DeArrowBranding>>("dearrow", &video_id_da)
            {
                return (true, val, None);
            }
            if !client_da.is_in_backoff() {
                metrics_da.network_fetches.fetch_add(1, Ordering::Relaxed);
            }
            match tokio::time::timeout(timeout_da, client_da.get_branding(&video_id_da)).await {
                Ok(Ok(val)) => {
                    let _ = cache_da.put_json(
                        "dearrow",
                        &video_id_da,
                        &val,
                        DEFAULT_DEARROW_TTL_SECS,
                    );
                    (false, val, None)
                }
                Ok(Err(e)) => (false, None, Some(format!("DeArrow: {e}"))),
                Err(_) => (false, None, Some("DeArrow: timeout".into())),
            }
        });

        let video_id_ryd = video_id.to_string();
        let cache_ryd = Arc::clone(&self.cache);
        let client_ryd = self.ryd.clone();
        let timeout_ryd = Duration::from_millis(self.config.ryd_timeout_ms);
        let enabled_ryd = settings.ryd_enabled;
        let metrics_ryd = Arc::clone(&self.metrics);
        let ryd_handle = tokio::spawn(async move {
            if !enabled_ryd {
                return (false, None, None);
            }
            if let Ok(Some(val)) = cache_ryd.get_json::<RydVotes>("ryd", &video_id_ryd) {
                return (true, Some(val), None);
            }
            if !client_ryd.is_in_backoff() {
                metrics_ryd.network_fetches.fetch_add(1, Ordering::Relaxed);
            }
            match tokio::time::timeout(timeout_ryd, client_ryd.get_votes(&video_id_ryd)).await {
                Ok(Ok(val)) => {
                    let _ = cache_ryd.put_json("ryd", &video_id_ryd, &val, DEFAULT_RYD_TTL_SECS);
                    (false, Some(val), None)
                }
                Ok(Err(e)) => (false, None, Some(format!("RYD: {e}"))),
                Err(_) => (false, None, Some("RYD: timeout".into())),
            }
        });

        let video_id_sb = video_id.to_string();
        let cache_sb = Arc::clone(&self.cache);
        let client_sb = self.sponsorblock.clone();
        let timeout_sb = Duration::from_millis(self.config.sponsorblock_timeout_ms);
        let enabled_sb = settings.sponsorblock_enabled;
        let cats_sb = settings.sponsorblock_categories.clone();
        let metrics_sb = Arc::clone(&self.metrics);
        let sb_handle = tokio::spawn(async move {
            if !enabled_sb {
                return (false, Vec::new(), None);
            }
            let key = format!("{video_id_sb}:{}", cats_sb.join(","));
            if let Ok(Some(val)) = cache_sb.get_json::<Vec<SponsorSegment>>("sponsorblock", &key) {
                return (true, val, None);
            }
            if !client_sb.is_in_backoff() {
                metrics_sb.network_fetches.fetch_add(1, Ordering::Relaxed);
            }
            let actions = vec!["skip".into(), "poi".into(), "chapter".into(), "mute".into()];
            match tokio::time::timeout(
                timeout_sb,
                client_sb.get_segments_for_categories_and_actions(&video_id_sb, &cats_sb, &actions),
            )
            .await
            {
                Ok(Ok(val)) => {
                    let _ =
                        cache_sb.put_json("sponsorblock", &key, &val, DEFAULT_SPONSORBLOCK_TTL_SECS);
                    (false, val, None)
                }
                Ok(Err(e)) => (false, Vec::new(), Some(format!("SponsorBlock: {e}"))),
                Err(_) => (false, Vec::new(), Some("SponsorBlock: timeout".into())),
            }
        });

        // Await all 3 concurrently running tasks over the shared pooled HTTP client (fail-open).
        let (da_hit, da_val, da_err) = da_handle
            .await
            .unwrap_or((false, None, Some("DeArrow: task cancelled".into())));
        let (ryd_hit, ryd_val, ryd_err) = ryd_handle
            .await
            .unwrap_or((false, None, Some("RYD: task cancelled".into())));
        let (sb_hit, sb_val, sb_err) = sb_handle
            .await
            .unwrap_or((false, Vec::new(), Some("SponsorBlock: task cancelled".into())));

        if da_hit {
            out.cache_hits.push("dearrow".into());
        }
        out.dearrow = da_val;
        if let Some(e) = da_err {
            out.errors.push(e);
        }

        if ryd_hit {
            out.cache_hits.push("ryd".into());
        }
        out.ryd = ryd_val;
        if let Some(e) = ryd_err {
            out.errors.push(e);
        }

        if sb_hit {
            out.cache_hits.push("sponsorblock".into());
        }
        out.sponsorblock = sb_val;
        if let Some(e) = sb_err {
            out.errors.push(e);
        }

        if settings.filter_pipeline_enabled {
            self.pipeline.apply_all(&mut out);
        }

        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    /// Minimal local HTTP test server (zero extra dev-dependencies!) that counts
    /// requests and supports delayed responses and 429 rate-limit simulation.
    async fn spawn_mock_server(
        hits: Arc<AtomicUsize>,
        delay_ms: u64,
        return_429_on_ryd: bool,
    ) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let hits = Arc::clone(&hits);
                tokio::spawn(async move {
                    let mut buf = [0u8; 2048];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    hits.fetch_add(1, Ordering::SeqCst);
                    if delay_ms > 0 {
                        tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                    }
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first_line = req.lines().next().unwrap_or("");
                    let (status, body) = if first_line.contains("/votes?videoId=") {
                        if return_429_on_ryd {
                            ("429 Too Many Requests", r#"{"error":"rate limit"}"#.to_string())
                        } else {
                            let vid = first_line
                                .split("videoId=")
                                .nth(1)
                                .and_then(|s| s.split_whitespace().next())
                                .unwrap_or("vid");
                            (
                                "200 OK",
                                format!(
                                    r#"{{"id":"{vid}","viewCount":500,"likes":40,"dislikes":10}}"#
                                ),
                            )
                        }
                    } else if first_line.contains("/api/branding/") {
                        (
                            "200 OK",
                            r#"{"vidA":{"titles":[{"title":"  Clean  Title ","votes":5,"locked":false,"original":false}],"thumbnails":[]},"vidB":{"titles":[{"title":"Second Title","votes":3,"locked":false,"original":false}],"thumbnails":[]}}"#.to_string(),
                        )
                    } else if first_line.contains("/api/skipSegments") {
                        (
                            "200 OK",
                            r#"[{"UUID":"s0","category":"sponsor","actionType":"skip","segment":[5.0,5.0],"locked":0,"votes":1},{"UUID":"s1","category":"sponsor","actionType":"skip","segment":[10.0,20.0],"locked":1,"votes":5}]"#.to_string(),
                        )
                    } else {
                        ("404 Not Found", "{}".to_string())
                    };
                    let resp = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                });
            }
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn batch_deduplicates_and_uses_sqlite_cache_on_second_call() {
        let hits = Arc::new(AtomicUsize::new(0));
        let base = spawn_mock_server(Arc::clone(&hits), 0, false).await;

        let mut cfg = AppConfig::default();
        cfg.sponsorblock_base_url = base.clone();
        cfg.ryd_base_url = base;
        let cache = Arc::new(CacheStore::open_in_memory().unwrap());
        let fetcher = UnifiedFetcher::new(cfg, cache).unwrap();

        let mut settings = UserSettings::default();
        settings.filter_pipeline_enabled = true;

        // First batch has duplicate "vidA" + "vidB"
        let resp1 = fetcher
            .enrich_batch(&["vidA".into(), "vidA".into(), "vidB".into()], &settings)
            .await;
        assert_eq!(resp1.items.len(), 2);
        assert_eq!(resp1.deduplicated_count, 1);
        assert_eq!(resp1.cache_hit_videos, 0);
        assert_eq!(
            resp1.items[0].dearrow.as_ref().unwrap().title.as_deref(),
            Some("Clean Title")
        );
        assert_eq!(resp1.items[0].filter_tags, vec!["sanitize-metadata"]);
        let first_hits = hits.load(Ordering::SeqCst);
        assert_eq!(first_hits, 6); // 2 unique videos * 3 sources

        // Second batch should be 100% SQLite cache hits with 0 new HTTP requests!
        let resp2 = fetcher
            .enrich_batch(&["vidA".into(), "vidB".into()], &settings)
            .await;
        assert_eq!(resp2.cache_hit_videos, 2);
        assert_eq!(hits.load(Ordering::SeqCst), first_hits);
    }

    #[tokio::test]
    async fn inflight_coalescing_deduplicates_concurrent_calls() {
        let hits = Arc::new(AtomicUsize::new(0));
        let base = spawn_mock_server(Arc::clone(&hits), 120, false).await;

        let mut cfg = AppConfig::default();
        cfg.sponsorblock_base_url = base.clone();
        cfg.ryd_base_url = base;
        let cache = Arc::new(CacheStore::open_in_memory().unwrap());
        let fetcher = Arc::new(UnifiedFetcher::new(cfg, cache).unwrap());
        let settings = UserSettings::default();

        // Fire 4 concurrent callers for the exact same video ID
        let (r1, r2, r3, r4) = tokio::join!(
            fetcher.enrich_one("vidA", &settings),
            fetcher.enrich_one("vidA", &settings),
            fetcher.enrich_one("vidA", &settings),
            fetcher.enrich_one("vidA", &settings),
        );
        assert_eq!(r1.video_id, "vidA");
        assert_eq!(r2.ryd.as_ref().unwrap().likes, 40);
        assert_eq!(r3.sponsorblock.len(), 2);
        assert_eq!(r4.errors.len(), 0);
        // Only 3 HTTP requests total (1 per source), NOT 12!
        assert_eq!(hits.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn ryd_429_triggers_backoff_without_breaking_other_sources() {
        let hits = Arc::new(AtomicUsize::new(0));
        let base = spawn_mock_server(Arc::clone(&hits), 0, true).await;

        let mut cfg = AppConfig::default();
        cfg.sponsorblock_base_url = base.clone();
        cfg.ryd_base_url = base;
        let cache = Arc::new(CacheStore::open_in_memory().unwrap());
        let fetcher = UnifiedFetcher::new(cfg, cache).unwrap();
        let settings = UserSettings::default();

        // 1st call gets 429 on RYD, but DeArrow & SponsorBlock still succeed (fail-open!)
        let r1 = fetcher.enrich_one("vidA", &settings).await;
        assert!(fetcher.is_ryd_in_backoff());
        assert!(r1.ryd.is_none());
        assert!(r1.dearrow.is_some());
        assert_eq!(r1.sponsorblock.len(), 2);
        assert!(r1.errors.iter().any(|e| e.contains("429")));
        let hits_after_first = hits.load(Ordering::SeqCst);
        assert_eq!(hits_after_first, 3);

        // 2nd call for a brand new video skips RYD network call due to active 429 backoff
        let r2 = fetcher.enrich_one("vidB", &settings).await;
        assert!(r2.ryd.is_none());
        assert!(r2.dearrow.is_some());
        // Only 2 HTTP calls (DeArrow + SponsorBlock), RYD skipped!
        assert_eq!(hits.load(Ordering::SeqCst), hits_after_first + 2);
    }

    #[tokio::test]
    async fn metrics_track_requests_coalescing_cache_hits_and_network_fetches() {
        let hits = Arc::new(AtomicUsize::new(0));
        let base = spawn_mock_server(Arc::clone(&hits), 80, false).await;

        let mut cfg = AppConfig::default();
        cfg.sponsorblock_base_url = base.clone();
        cfg.ryd_base_url = base;
        let cache = Arc::new(CacheStore::open_in_memory().unwrap());
        let fetcher = Arc::new(UnifiedFetcher::new(cfg, cache).unwrap());
        let settings = UserSettings::default();

        // 3 concurrent calls -> 1 leader (3 network fetches) + 2 coalesced hits
        let (_a, _b, _c) = tokio::join!(
            fetcher.enrich_one("vidM", &settings),
            fetcher.enrich_one("vidM", &settings),
            fetcher.enrich_one("vidM", &settings),
        );
        let m1 = fetcher.metrics();
        assert_eq!(m1.total_requests, 3);
        assert_eq!(m1.coalesced_hits, 2);
        assert_eq!(m1.cache_hit_videos, 0);
        assert_eq!(m1.network_fetches, 3);
        assert!(m1.avg_latency_ms > 0);

        // Subsequent sequential call -> 100% cache hit, no new network fetches
        let cached = fetcher.enrich_one("vidM", &settings).await;
        assert!(!cached.cache_hits.is_empty());
        let m2 = fetcher.metrics();
        assert_eq!(m2.total_requests, 4);
        assert_eq!(m2.coalesced_hits, 2);
        assert_eq!(m2.cache_hit_videos, 1);
        assert_eq!(m2.network_fetches, 3);
    }
}
