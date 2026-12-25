//! SQLite-backed key/value cache with per-entry TTL (bundled `libsqlite3`).

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};
use serde::{de::DeserializeOwned, Deserialize, Serialize};

use crate::error::CoreError;

#[derive(Debug, Clone, Serialize)]
pub struct CacheStats {
    pub total_entries: u64,
    pub fresh_entries: u64,
    pub namespaces: Vec<NamespaceCount>,
}

#[derive(Debug, Clone, Serialize)]
pub struct NamespaceCount {
    pub namespace: String,
    pub count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct VideoIndexEntry {
    pub video_id: String,
    #[serde(default)]
    pub original_title: String,
    #[serde(default)]
    pub dearrow_title: String,
    #[serde(default)]
    pub channel: String,
    #[serde(default)]
    pub transcript: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VideoSearchHit {
    pub video_id: String,
    pub original_title: String,
    pub dearrow_title: String,
    pub channel: String,
    pub snippet: String,
    pub has_transcript: bool,
    pub updated_unix: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct IndexStats {
    pub indexed_videos: u64,
    pub with_transcripts: u64,
    pub fts_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CachePerfStats {
    pub wal_enabled: bool,
    pub page_size: u64,
    pub db_bytes: u64,
    pub cache_entries: u64,
    pub indexed_videos: u64,
}

pub struct CacheStore {
    conn: Mutex<Connection>,
    fts_enabled: bool,
    db_path: Option<PathBuf>,
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl CacheStore {
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self, CoreError> {
        let path_ref = path.as_ref();
        if let Some(parent) = path_ref.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| CoreError::Storage(format!("create cache dir: {e}")))?;
            }
        }
        let conn = Connection::open(path_ref)?;
        Self::init_conn(conn, Some(path_ref.to_path_buf()))
    }

    pub fn open_in_memory() -> Result<Self, CoreError> {
        let conn = Connection::open_in_memory()?;
        Self::init_conn(conn, None)
    }

    fn init_conn(conn: Connection, db_path: Option<PathBuf>) -> Result<Self, CoreError> {
        // Apply high-performance SQLite pragmas cleanly on file-backed DBs
        // (gracefully ignored if unavailable on the target filesystem or in-memory DB).
        if db_path.is_some() {
            let _ = conn.busy_timeout(Duration::from_millis(3_000));
            let _ = conn.query_row("PRAGMA journal_mode = WAL;", [], |r| r.get::<_, String>(0));
            for pragma in [
                "PRAGMA synchronous = NORMAL;",
                "PRAGMA temp_store = MEMORY;",
                "PRAGMA mmap_size = 67108864;",
                "PRAGMA cache_size = -8000;",
            ] {
                let _ = conn.execute_batch(pragma);
            }
        } else {
            let _ = conn.execute_batch("PRAGMA temp_store = MEMORY;");
            let _ = conn.execute_batch("PRAGMA cache_size = -8000;");
        }

        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS kv_cache (
                 namespace TEXT NOT NULL,
                 cache_key TEXT NOT NULL,
                 payload_json TEXT NOT NULL,
                 updated_unix INTEGER NOT NULL,
                 ttl_secs INTEGER NOT NULL,
                 PRIMARY KEY (namespace, cache_key)
             );
             CREATE TABLE IF NOT EXISTS video_history (
                 video_id TEXT PRIMARY KEY,
                 original_title TEXT NOT NULL DEFAULT '',
                 dearrow_title TEXT NOT NULL DEFAULT '',
                 channel TEXT NOT NULL DEFAULT '',
                 transcript TEXT NOT NULL DEFAULT '',
                 updated_unix INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_video_history_updated
                 ON video_history (updated_unix DESC);",
        )?;
        // Probe SQLite FTS5 availability cleanly (fail-open fallback to LIKE search if unavailable).
        let fts_enabled = conn
            .execute_batch(
                "CREATE VIRTUAL TABLE IF NOT EXISTS video_fts USING fts5(
                     video_id,
                     original_title,
                     dearrow_title,
                     channel,
                     transcript,
                     tokenize = 'unicode61'
                 );",
            )
            .is_ok();
        Ok(Self {
            conn: Mutex::new(conn),
            fts_enabled,
            db_path,
        })
    }

    pub fn is_fts_enabled(&self) -> bool {
        self.fts_enabled
    }

    pub fn get_raw_fresh(&self, namespace: &str, key: &str) -> Result<Option<String>, CoreError> {
        self.get_raw_fresh_at(namespace, key, now_unix())
    }

    pub fn get_raw_fresh_at(
        &self,
        namespace: &str,
        key: &str,
        current_unix: i64,
    ) -> Result<Option<String>, CoreError> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| CoreError::Storage("cache mutex poisoned".into()))?;
        let row: Option<(String, i64, i64)> = guard
            .query_row(
                "SELECT payload_json, updated_unix, ttl_secs FROM kv_cache WHERE namespace = ?1 AND cache_key = ?2",
                params![namespace, key],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        match row {
            Some((payload, updated, ttl)) if ttl <= 0 || current_unix.saturating_sub(updated) < ttl => {
                Ok(Some(payload))
            }
            Some(_) => {
                let _ = guard.execute(
                    "DELETE FROM kv_cache WHERE namespace = ?1 AND cache_key = ?2",
                    params![namespace, key],
                );
                Ok(None)
            }
            None => Ok(None),
        }
    }

    pub fn put_raw(
        &self,
        namespace: &str,
        key: &str,
        payload_json: &str,
        ttl_secs: i64,
    ) -> Result<(), CoreError> {
        self.put_raw_at(namespace, key, payload_json, ttl_secs, now_unix())
    }

    pub fn put_raw_at(
        &self,
        namespace: &str,
        key: &str,
        payload_json: &str,
        ttl_secs: i64,
        updated_unix: i64,
    ) -> Result<(), CoreError> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| CoreError::Storage("cache mutex poisoned".into()))?;
        guard.execute(
            "INSERT INTO kv_cache (namespace, cache_key, payload_json, updated_unix, ttl_secs)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(namespace, cache_key) DO UPDATE SET
               payload_json = excluded.payload_json,
               updated_unix = excluded.updated_unix,
               ttl_secs = excluded.ttl_secs",
            params![namespace, key, payload_json, updated_unix, ttl_secs.max(0)],
        )?;
        Ok(())
    }

    pub fn get_json<T: DeserializeOwned>(
        &self,
        namespace: &str,
        key: &str,
    ) -> Result<Option<T>, CoreError> {
        match self.get_raw_fresh(namespace, key)? {
            Some(raw) => Ok(Some(serde_json::from_str(&raw)?)),
            None => Ok(None),
        }
    }

    pub fn put_json<T: Serialize>(
        &self,
        namespace: &str,
        key: &str,
        value: &T,
        ttl_secs: i64,
    ) -> Result<(), CoreError> {
        let raw = serde_json::to_string(value)?;
        self.put_raw(namespace, key, &raw, ttl_secs)
    }

    pub fn delete(&self, namespace: &str, key: &str) -> Result<(), CoreError> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| CoreError::Storage("cache mutex poisoned".into()))?;
        guard.execute(
            "DELETE FROM kv_cache WHERE namespace = ?1 AND cache_key = ?2",
            params![namespace, key],
        )?;
        Ok(())
    }

    pub fn clear_namespace(&self, namespace: &str) -> Result<usize, CoreError> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| CoreError::Storage("cache mutex poisoned".into()))?;
        let removed = guard.execute(
            "DELETE FROM kv_cache WHERE namespace = ?1",
            params![namespace],
        )?;
        Ok(removed)
    }

    pub fn clear_all(&self) -> Result<usize, CoreError> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| CoreError::Storage("cache mutex poisoned".into()))?;
        let removed = guard.execute("DELETE FROM kv_cache", [])?;
        Ok(removed)
    }

    pub fn stats(&self) -> Result<CacheStats, CoreError> {
        let now = now_unix();
        let guard = self
            .conn
            .lock()
            .map_err(|_| CoreError::Storage("cache mutex poisoned".into()))?;
        let total: i64 = guard.query_row("SELECT COUNT(*) FROM kv_cache", [], |r| r.get(0))?;
        let fresh: i64 = guard.query_row(
            "SELECT COUNT(*) FROM kv_cache WHERE ttl_secs <= 0 OR (?1 - updated_unix) < ttl_secs",
            params![now],
            |r| r.get(0),
        )?;
        let mut stmt = guard.prepare(
            "SELECT namespace, COUNT(*) FROM kv_cache GROUP BY namespace ORDER BY namespace ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            let count: i64 = r.get(1)?;
            Ok(NamespaceCount {
                namespace: r.get(0)?,
                count: count.max(0) as u64,
            })
        })?;
        let mut namespaces = Vec::new();
        for row in rows {
            namespaces.push(row?);
        }
        Ok(CacheStats {
            total_entries: total.max(0) as u64,
            fresh_entries: fresh.max(0) as u64,
            namespaces,
        })
    }

    /// Upserts a video entry into `video_history` (preserving non-empty existing fields)
    /// and updates the FTS5 virtual table while enforcing retention and size caps.
    pub fn upsert_video_index(
        &self,
        entry: &VideoIndexEntry,
        max_entries: usize,
        retention_days: i64,
    ) -> Result<(), CoreError> {
        self.upsert_video_index_at(entry, max_entries, retention_days, now_unix())
    }

    pub fn upsert_video_index_at(
        &self,
        entry: &VideoIndexEntry,
        max_entries: usize,
        retention_days: i64,
        updated_unix: i64,
    ) -> Result<(), CoreError> {
        let vid = entry.video_id.trim();
        if vid.is_empty() {
            return Err(CoreError::InvalidInput("video_id is empty".into()));
        }

        let guard = self
            .conn
            .lock()
            .map_err(|_| CoreError::Storage("cache mutex poisoned".into()))?;

        // Merge with existing non-empty fields so enriching DeArrow never wipes a cached transcript.
        let existing: Option<(String, String, String, String)> = guard
            .query_row(
                "SELECT original_title, dearrow_title, channel, transcript
                 FROM video_history WHERE video_id = ?1",
                params![vid],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;

        let (prev_orig, prev_da, prev_ch, prev_tr) = existing.unwrap_or_default();
        let orig = pick_non_empty(&entry.original_title, &prev_orig);
        let da = pick_non_empty(&entry.dearrow_title, &prev_da);
        let ch = pick_non_empty(&entry.channel, &prev_ch);
        let tr = pick_non_empty(&entry.transcript, &prev_tr);

        guard.execute(
            "INSERT INTO video_history
                (video_id, original_title, dearrow_title, channel, transcript, updated_unix)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(video_id) DO UPDATE SET
               original_title = excluded.original_title,
               dearrow_title = excluded.dearrow_title,
               channel = excluded.channel,
               transcript = excluded.transcript,
               updated_unix = excluded.updated_unix",
            params![vid, orig, da, ch, tr, updated_unix],
        )?;

        if self.fts_enabled {
            let _ = guard.execute("DELETE FROM video_fts WHERE video_id = ?1", params![vid]);
            let _ = guard.execute(
                "INSERT INTO video_fts (video_id, original_title, dearrow_title, channel, transcript)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![vid, orig, da, ch, tr],
            );
        }

        // Enforce age retention cap if configured (> 0 days).
        if retention_days > 0 {
            let cutoff = updated_unix.saturating_sub(retention_days.saturating_mul(86_400));
            let stale_ids = {
                let mut stmt = guard.prepare(
                    "SELECT video_id FROM video_history WHERE updated_unix < ?1",
                )?;
                let iter = stmt.query_map(params![cutoff], |r| r.get::<_, String>(0))?;
                let mut ids = Vec::new();
                for id in iter.flatten() {
                    ids.push(id);
                }
                ids
            };
            for id in stale_ids {
                let _ = guard.execute(
                    "DELETE FROM video_history WHERE video_id = ?1",
                    params![id],
                );
                if self.fts_enabled {
                    let _ = guard.execute("DELETE FROM video_fts WHERE video_id = ?1", params![id]);
                }
            }
        }

        // Enforce max entry count cap (evict oldest entries first).
        if max_entries > 0 {
            let excess_ids = {
                let mut stmt = guard.prepare(
                    "SELECT video_id FROM video_history
                     ORDER BY updated_unix DESC, rowid DESC
                     LIMIT -1 OFFSET ?1",
                )?;
                let iter = stmt.query_map(params![max_entries as i64], |r| r.get::<_, String>(0))?;
                let mut ids = Vec::new();
                for id in iter.flatten() {
                    ids.push(id);
                }
                ids
            };
            for id in excess_ids {
                let _ = guard.execute(
                    "DELETE FROM video_history WHERE video_id = ?1",
                    params![id],
                );
                if self.fts_enabled {
                    let _ = guard.execute("DELETE FROM video_fts WHERE video_id = ?1", params![id]);
                }
            }
        }

        Ok(())
    }

    /// Searches local video history & transcript cache using SQLite FTS5 BM25 ranking
    /// (with safe `LIKE` fallback for unspaced Unicode/Thai substrings or if FTS5 misses).
    pub fn search_videos(&self, query: &str, limit: usize) -> Result<Vec<VideoSearchHit>, CoreError> {
        let cap = limit.clamp(1, 50) as i64;
        let trimmed = query.trim();
        let guard = self
            .conn
            .lock()
            .map_err(|_| CoreError::Storage("cache mutex poisoned".into()))?;

        // Empty query returns the most recently watched/inspected entries.
        if trimmed.is_empty() {
            let mut stmt = guard.prepare(
                "SELECT video_id, original_title, dearrow_title, channel, transcript, updated_unix
                 FROM video_history
                 ORDER BY updated_unix DESC
                 LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![cap], |r| {
                let transcript: String = r.get(4)?;
                Ok(VideoSearchHit {
                    video_id: r.get(0)?,
                    original_title: r.get(1)?,
                    dearrow_title: r.get(2)?,
                    channel: r.get(3)?,
                    snippet: preview_snippet(&transcript, 100),
                    has_transcript: !transcript.trim().is_empty(),
                    updated_unix: r.get(5)?,
                })
            })?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            return Ok(out);
        }

        let mut out = Vec::new();
        if self.fts_enabled {
            if let Some(match_expr) = build_fts5_match_query(trimmed) {
                if let Ok(mut stmt) = guard.prepare(
                    "SELECT h.video_id, h.original_title, h.dearrow_title, h.channel,
                            CASE
                                WHEN length(h.transcript) > 0 THEN snippet(video_fts, 4, '[', ']', '...', 12)
                                ELSE ''
                            END AS snip,
                            length(trim(h.transcript)) > 0,
                            h.updated_unix
                     FROM video_fts
                     JOIN video_history h ON h.video_id = video_fts.video_id
                     WHERE video_fts MATCH ?1
                     ORDER BY bm25(video_fts), h.updated_unix DESC
                     LIMIT ?2",
                ) {
                    if let Ok(rows) = stmt.query_map(params![match_expr, cap], |r| {
                        let has_tr: i64 = r.get(5)?;
                        Ok(VideoSearchHit {
                            video_id: r.get(0)?,
                            original_title: r.get(1)?,
                            dearrow_title: r.get(2)?,
                            channel: r.get(3)?,
                            snippet: r.get(4)?,
                            has_transcript: has_tr != 0,
                            updated_unix: r.get(6)?,
                        })
                    }) {
                        for row in rows.flatten() {
                            out.push(row);
                        }
                    }
                }
            }
        }

        // Fallback LIKE scan for substring queries (especially unspaced Thai text or partial IDs).
        if out.is_empty() {
            let pattern = format!("%{}%", trimmed.replace('%', "\\%").replace('_', "\\_"));
            let mut stmt = guard.prepare(
                "SELECT video_id, original_title, dearrow_title, channel, transcript, updated_unix
                 FROM video_history
                 WHERE video_id LIKE ?1 ESCAPE '\\'
                    OR original_title LIKE ?1 ESCAPE '\\'
                    OR dearrow_title LIKE ?1 ESCAPE '\\'
                    OR channel LIKE ?1 ESCAPE '\\'
                    OR transcript LIKE ?1 ESCAPE '\\'
                 ORDER BY updated_unix DESC
                 LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![pattern, cap], |r| {
                let transcript: String = r.get(4)?;
                Ok(VideoSearchHit {
                    video_id: r.get(0)?,
                    original_title: r.get(1)?,
                    dearrow_title: r.get(2)?,
                    channel: r.get(3)?,
                    snippet: preview_snippet(&transcript, 100),
                    has_transcript: !transcript.trim().is_empty(),
                    updated_unix: r.get(5)?,
                })
            })?;
            for row in rows {
                out.push(row?);
            }
        }

        Ok(out)
    }

    pub fn index_stats(&self) -> Result<IndexStats, CoreError> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| CoreError::Storage("cache mutex poisoned".into()))?;
        let indexed: i64 = guard.query_row("SELECT COUNT(*) FROM video_history", [], |r| r.get(0))?;
        let with_tr: i64 = guard.query_row(
            "SELECT COUNT(*) FROM video_history WHERE length(trim(transcript)) > 0",
            [],
            |r| r.get(0),
        )?;
        Ok(IndexStats {
            indexed_videos: indexed.max(0) as u64,
            with_transcripts: with_tr.max(0) as u64,
            fts_enabled: self.fts_enabled,
        })
    }

    pub fn clear_index(&self) -> Result<usize, CoreError> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| CoreError::Storage("cache mutex poisoned".into()))?;
        let removed = guard.execute("DELETE FROM video_history", [])?;
        if self.fts_enabled {
            let _ = guard.execute("DELETE FROM video_fts", []);
        }
        Ok(removed)
    }

    /// Returns lightweight SQLite runtime performance and footprint stats.
    pub fn perf_stats(&self) -> CachePerfStats {
        let guard = match self.conn.lock() {
            Ok(g) => g,
            Err(_) => return CachePerfStats::default(),
        };
        let wal_enabled = guard
            .query_row("PRAGMA journal_mode;", [], |r| r.get::<_, String>(0))
            .map(|m| m.eq_ignore_ascii_case("wal"))
            .unwrap_or(false);
        let page_size = guard
            .query_row("PRAGMA page_size;", [], |r| r.get::<_, i64>(0))
            .map(|v| v.max(0) as u64)
            .unwrap_or(0);
        let page_count = guard
            .query_row("PRAGMA page_count;", [], |r| r.get::<_, i64>(0))
            .map(|v| v.max(0) as u64)
            .unwrap_or(0);
        let cache_entries = guard
            .query_row("SELECT COUNT(*) FROM kv_cache", [], |r| r.get::<_, i64>(0))
            .map(|v| v.max(0) as u64)
            .unwrap_or(0);
        let indexed_videos = guard
            .query_row("SELECT COUNT(*) FROM video_history", [], |r| r.get::<_, i64>(0))
            .map(|v| v.max(0) as u64)
            .unwrap_or(0);

        let disk_bytes = self.db_path.as_ref().map_or(0u64, |p| {
            let base = p.to_string_lossy();
            let main = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
            let wal = std::fs::metadata(format!("{base}-wal"))
                .map(|m| m.len())
                .unwrap_or(0);
            let shm = std::fs::metadata(format!("{base}-shm"))
                .map(|m| m.len())
                .unwrap_or(0);
            main.saturating_add(wal).saturating_add(shm)
        });
        let db_bytes = if disk_bytes > 0 {
            disk_bytes
        } else {
            page_size.saturating_mul(page_count)
        };

        CachePerfStats {
            wal_enabled,
            page_size,
            db_bytes,
            cache_entries,
            indexed_videos,
        }
    }

    /// Runs `PRAGMA optimize;` so SQLite refreshes query planner statistics cheaply.
    pub fn optimize(&self) -> Result<(), CoreError> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| CoreError::Storage("cache mutex poisoned".into()))?;
        guard.execute_batch("PRAGMA optimize;")?;
        Ok(())
    }
}

fn pick_non_empty<'a>(candidate: &'a str, fallback: &'a str) -> String {
    let c = candidate.trim();
    if !c.is_empty() {
        c.to_string()
    } else {
        fallback.to_string()
    }
}

fn preview_snippet(text: &str, max_chars: usize) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = collapsed.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}...")
    } else {
        head
    }
}

/// Converts raw user input into a safe FTS5 prefix query (`"term1"* "term2"*`).
fn build_fts5_match_query(raw: &str) -> Option<String> {
    let terms: Vec<String> = raw
        .split_whitespace()
        .map(|t| t.replace('"', "").trim().to_string())
        .filter(|t| !t.is_empty())
        .take(8)
        .map(|t| format!("\"{t}\"*"))
        .collect();
    if terms.is_empty() {
        None
    } else {
        Some(terms.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sqlite_cache_respects_ttl_and_clears_namespaces() {
        let store = CacheStore::open_in_memory().unwrap();
        store.put_raw_at("dearrow", "vid1", r#"{"ok":true}"#, 60, 1000).unwrap();
        store.put_raw_at("ryd", "vid1", r#"{"likes":5}"#, 0, 1000).unwrap();

        // Still fresh at 1059
        assert!(store.get_raw_fresh_at("dearrow", "vid1", 1059).unwrap().is_some());
        // Expired at 1060
        assert!(store.get_raw_fresh_at("dearrow", "vid1", 1060).unwrap().is_none());
        // ttl_secs = 0 persists
        assert!(store.get_raw_fresh_at("ryd", "vid1", 999999).unwrap().is_some());

        let stats = store.stats().unwrap();
        assert_eq!(stats.total_entries, 1);
        assert_eq!(store.clear_namespace("ryd").unwrap(), 1);
        assert_eq!(store.stats().unwrap().total_entries, 0);
    }

    #[test]
    fn fts5_indexes_searches_merges_and_enforces_caps() {
        let store = CacheStore::open_in_memory().unwrap();
        assert!(store.is_fts_enabled(), "bundled sqlite should enable FTS5");

        let now = 2_000_000i64;
        // Insert entry with original title + channel + transcript
        store
            .upsert_video_index_at(
                &VideoIndexEntry {
                    video_id: "vid-rust-1".into(),
                    original_title: "Learn Rust Async Tokio Fast".into(),
                    dearrow_title: String::new(),
                    channel: "Systems Lab".into(),
                    transcript: "Today we build a connection pool with SQLite FTS5 indexing.".into(),
                },
                3,
                30,
                now - 100,
            )
            .unwrap();

        // Updating only dearrow_title must preserve existing channel + transcript!
        store
            .upsert_video_index_at(
                &VideoIndexEntry {
                    video_id: "vid-rust-1".into(),
                    original_title: String::new(),
                    dearrow_title: "Clean Rust Async Guide".into(),
                    channel: String::new(),
                    transcript: String::new(),
                },
                3,
                30,
                now - 50,
            )
            .unwrap();

        // Add Thai video (tests unicode substring fallback cleanly)
        store
            .upsert_video_index_at(
                &VideoIndexEntry {
                    video_id: "vid-th-1".into(),
                    original_title: "สอนเขียนโค้ดภาษา Rust เบื้องต้น".into(),
                    dearrow_title: String::new(),
                    channel: "DevThai".into(),
                    transcript: "คลิปนี้สอนเรื่องแคชและฐานข้อมูลแบบเร็ว".into(),
                },
                3,
                30,
                now - 20,
            )
            .unwrap();

        let fts_hits = store.search_videos("connection pool", 10).unwrap();
        assert_eq!(fts_hits.len(), 1);
        assert_eq!(fts_hits[0].video_id, "vid-rust-1");
        assert_eq!(fts_hits[0].dearrow_title, "Clean Rust Async Guide");
        assert_eq!(fts_hits[0].channel, "Systems Lab");
        assert!(fts_hits[0].has_transcript);
        assert!(fts_hits[0].snippet.contains("connection"));

        let th_hits = store.search_videos("สอนเขียนโค้ด", 10).unwrap();
        assert_eq!(th_hits.len(), 1);
        assert_eq!(th_hits[0].video_id, "vid-th-1");

        // Enforce retention cap (older than 30 days evicted) and max_entries=2 cap
        store
            .upsert_video_index_at(
                &VideoIndexEntry {
                    video_id: "vid-stale".into(),
                    original_title: "Very Old Video".into(),
                    ..Default::default()
                },
                2,
                30,
                now - (40 * 86_400),
            )
            .unwrap();
        store
            .upsert_video_index_at(
                &VideoIndexEntry {
                    video_id: "vid-new".into(),
                    original_title: "Newest Clip".into(),
                    ..Default::default()
                },
                2,
                30,
                now,
            )
            .unwrap();

        let stats = store.index_stats().unwrap();
        assert_eq!(stats.indexed_videos, 2);
        assert!(store.search_videos("Very Old", 5).unwrap().is_empty());
        assert_eq!(store.clear_index().unwrap(), 2);
        assert_eq!(store.index_stats().unwrap().indexed_videos, 0);
    }

    #[test]
    fn file_db_enables_wal_pragmas_reports_perf_stats_and_optimizes() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ytforge_cache_perf_{}_{}",
            std::process::id(),
            unique
        ));
        let db_path = dir.join("cache.sqlite");

        {
            let store = CacheStore::open(&db_path).unwrap();
            store
                .put_raw("dearrow", "vid-wal", r#"{"title":"Fast"}"#, 300)
                .unwrap();
            store
                .upsert_video_index(
                    &VideoIndexEntry {
                        video_id: "vid-wal".into(),
                        original_title: "WAL Mode Check".into(),
                        channel: "YTForge".into(),
                        ..Default::default()
                    },
                    100,
                    30,
                )
                .unwrap();

            let stats = store.perf_stats();
            assert!(stats.wal_enabled, "file-backed DB should enable WAL mode");
            assert!(stats.page_size > 0, "SQLite page_size should be reported");
            assert!(stats.db_bytes > 0, "file-backed DB should report non-zero db_bytes");
            assert_eq!(stats.cache_entries, 1);
            assert_eq!(stats.indexed_videos, 1);

            store.optimize().unwrap();
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
