//! Plugin registry (`index.json`) parser and SHA-256 verifier (Sunbird-style).
//! Reuses pure FIPS 180-4 `sha256` from `integrations::dearrow`.

use std::time::Duration;

use reqwest::Client;
use serde::{Deserialize, Serialize};

use crate::config::YTFORGE_VERSION;
use crate::error::CoreError;
use crate::integrations::dearrow::sha256;

pub const MAX_INDEX_BYTES: usize = 512 * 1024;
pub const MAX_PLUGIN_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PluginRegistryIndex {
    pub schema_version: u32,
    #[serde(default)]
    pub plugins: Vec<RegistryPluginEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RegistryPluginEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default = "default_runtime")]
    pub runtime: String,
    #[serde(default)]
    pub description: String,
    pub url: String,
    pub sha256: String,
    #[serde(default = "default_min_version")]
    pub min_version: String,
    #[serde(default)]
    pub permissions: Vec<String>,
}

fn default_runtime() -> String {
    "js".to_string()
}

fn default_min_version() -> String {
    "0.1.0".to_string()
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = sha256(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

pub fn verify_sha256(bytes: &[u8], expected_hex: &str) -> Result<(), CoreError> {
    let expected = expected_hex.trim().to_ascii_lowercase();
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(CoreError::Security(
            "expected sha256 must be a 64-character hex digest".into(),
        ));
    }
    let actual = sha256_hex(bytes);
    if actual != expected {
        return Err(CoreError::Security(format!(
            "plugin sha256 mismatch (expected {expected}, got {actual})"
        )));
    }
    Ok(())
}

fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let cleaned = raw.trim().trim_start_matches('v');
    let core = cleaned.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

pub fn is_compatible_min_version(current_version: &str, min_version: &str) -> bool {
    match (parse_semver(current_version), parse_semver(min_version)) {
        (Some(cur), Some(min)) => cur >= min,
        _ => false,
    }
}

pub fn validate_plugin_id(id: &str) -> Result<(), CoreError> {
    let trimmed = id.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err(CoreError::InvalidInput("plugin id length must be 1..=64".into()));
    }
    if !trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(CoreError::InvalidInput(
            "plugin id may only contain ASCII letters, digits, '-', '_'".into(),
        ));
    }
    Ok(())
}

pub fn ensure_https_url(raw_url: &str) -> Result<reqwest::Url, CoreError> {
    let url = reqwest::Url::parse(raw_url.trim())
        .map_err(|e| CoreError::InvalidInput(format!("invalid url: {e}")))?;
    if url.scheme() != "https" {
        return Err(CoreError::Security(format!(
            "only https:// URLs are allowed (got {}://)",
            url.scheme()
        )));
    }
    let host = url
        .host_str()
        .ok_or_else(|| CoreError::InvalidInput("url missing host".into()))?;
    if host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" || host == "::1" {
        return Err(CoreError::Security(
            "loopback hosts are blocked for plugin registry downloads".into(),
        ));
    }
    Ok(url)
}

pub fn parse_registry_index(json: &str) -> Result<PluginRegistryIndex, CoreError> {
    if json.len() > MAX_INDEX_BYTES {
        return Err(CoreError::Security("registry index exceeds 512 KB limit".into()));
    }
    let index: PluginRegistryIndex = serde_json::from_str(json)?;
    if index.schema_version != 1 {
        return Err(CoreError::Parse(format!(
            "unsupported registry schema_version {}",
            index.schema_version
        )));
    }
    for entry in &index.plugins {
        validate_plugin_id(&entry.id)?;
        ensure_https_url(&entry.url)?;
    }
    Ok(index)
}

pub fn compatible_entries(index: &PluginRegistryIndex) -> Vec<&RegistryPluginEntry> {
    index
        .plugins
        .iter()
        .filter(|e| is_compatible_min_version(YTFORGE_VERSION, &e.min_version))
        .collect()
}

pub async fn fetch_registry_index(index_url: &str) -> Result<PluginRegistryIndex, CoreError> {
    let url = ensure_https_url(index_url)?;
    let http = Client::builder()
        .timeout(Duration::from_secs(10))
        .connect_timeout(Duration::from_secs(6))
        .build()?;
    let resp = http.get(url).send().await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(CoreError::HttpStatus {
            status: status.as_u16(),
            message: "failed to fetch plugin registry index".into(),
        });
    }
    let bytes = resp.bytes().await?;
    if bytes.len() > MAX_INDEX_BYTES {
        return Err(CoreError::Security("registry index exceeds 512 KB limit".into()));
    }
    let text = String::from_utf8(bytes.to_vec())
        .map_err(|_| CoreError::Parse("registry index is not valid UTF-8".into()))?;
    parse_registry_index(&text)
}

pub async fn download_verified_plugin_bytes(
    entry: &RegistryPluginEntry,
) -> Result<Vec<u8>, CoreError> {
    validate_plugin_id(&entry.id)?;
    if !is_compatible_min_version(YTFORGE_VERSION, &entry.min_version) {
        return Err(CoreError::Security(format!(
            "plugin {} requires ytforge >= {} (current {})",
            entry.id, entry.min_version, YTFORGE_VERSION
        )));
    }
    let url = ensure_https_url(&entry.url)?;
    let http = Client::builder()
        .timeout(Duration::from_secs(15))
        .connect_timeout(Duration::from_secs(6))
        .build()?;
    let resp = http.get(url).send().await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(CoreError::HttpStatus {
            status: status.as_u16(),
            message: format!("failed to download plugin {}", entry.id),
        });
    }
    let bytes = resp.bytes().await?;
    if bytes.len() > MAX_PLUGIN_BYTES {
        return Err(CoreError::Security("plugin bundle exceeds 1 MB limit".into()));
    }
    verify_sha256(&bytes, &entry.sha256)?;
    Ok(bytes.to_vec())
}

pub async fn download_verified_plugin(entry: &RegistryPluginEntry) -> Result<String, CoreError> {
    let bytes = download_verified_plugin_bytes(entry).await?;
    String::from_utf8(bytes)
        .map_err(|_| CoreError::Parse("plugin source is not valid UTF-8".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_sha256_and_rejects_mismatch() {
        let data = b"console.log('hi');";
        let digest = sha256_hex(data);
        assert!(verify_sha256(data, &digest).is_ok());
        assert!(verify_sha256(b"tampered", &digest).is_err());
        assert!(verify_sha256(data, "short").is_err());
    }

    #[test]
    fn checks_semver_and_rejects_insecure_urls() {
        assert!(is_compatible_min_version("0.1.0", "0.1.0"));
        assert!(is_compatible_min_version("0.2.0", "0.1.5"));
        assert!(!is_compatible_min_version("0.1.0", "0.2.0"));
        assert!(ensure_https_url("http://example.com/a.js").is_err());
        assert!(ensure_https_url("https://localhost/a.js").is_err());
        assert!(ensure_https_url("https://example.com/plugins/a.js").is_ok());
        assert!(validate_plugin_id("../evil").is_err());
        assert!(validate_plugin_id("hello-video-info").is_ok());
    }
}
