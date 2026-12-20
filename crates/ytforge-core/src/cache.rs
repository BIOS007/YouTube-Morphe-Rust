//! SQLite-backed key/value cache with per-entry TTL (bundled `libsqlite3`).

use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};
use serde::{de::DeserializeOwned, Serialize};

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

pub struct CacheStore {
    conn: Mutex<Connection>,
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl CacheStore {
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self, CoreError> {
        if let Some(parent) = path.as_ref().parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| CoreError::Storage(format!("create cache dir: {e}")))?;
            }
        }
        let conn = Connection::open(path)?;
        Self::init_conn(conn)
    }

    pub fn open_in_memory() -> Result<Self, CoreError> {
        let conn = Connection::open_in_memory()?;
        Self::init_conn(conn)
    }

    fn init_conn(conn: Connection) -> Result<Self, CoreError> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS kv_cache (
                 namespace TEXT NOT NULL,
                 cache_key TEXT NOT NULL,
                 payload_json TEXT NOT NULL,
                 updated_unix INTEGER NOT NULL,
                 ttl_secs INTEGER NOT NULL,
                 PRIMARY KEY (namespace, cache_key)
             );",
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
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
}
