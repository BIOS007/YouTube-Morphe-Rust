//! Capability header parser (`// @permissions ...`) inspired by Sunbird.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use ytforge_core::error::CoreError;
use ytforge_core::registry::validate_plugin_id;

pub const ALLOWED_PERMISSIONS: &[&str] = &[
    "http_public",
    "storage",
    "ui_toast",
    "player_read",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PluginHeader {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub permissions: BTreeSet<String>,
}

/// Parses metadata header lines (`// @key value`) from the top of a QuickJS `.js` plugin file.
pub fn parse_plugin_header(fallback_id: &str, source: &str) -> Result<PluginHeader, CoreError> {
    let mut id: Option<String> = None;
    let mut name: Option<String> = None;
    let mut version: Option<String> = None;
    let mut description: Option<String> = None;
    let mut permissions = BTreeSet::new();

    for line in source.lines().take(48) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some(comment) = trimmed.strip_prefix("//") else {
            break;
        };
        let body = comment.trim();
        let Some(tag) = body.strip_prefix('@') else {
            continue;
        };
        let mut parts = tag.splitn(2, char::is_whitespace);
        let key = parts.next().unwrap_or("").trim().to_ascii_lowercase();
        let val = parts.next().unwrap_or("").trim();
        if val.is_empty() {
            continue;
        }
        match key.as_str() {
            "id" => id = Some(val.to_string()),
            "name" => name = Some(val.to_string()),
            "version" => version = Some(val.to_string()),
            "description" => description = Some(val.to_string()),
            "permissions" => {
                for raw in val.split([',', ' ']) {
                    let p = raw.trim().to_ascii_lowercase();
                    if p.is_empty() {
                        continue;
                    }
                    if !ALLOWED_PERMISSIONS.contains(&p.as_str()) {
                        return Err(CoreError::PermissionDenied(format!(
                            "unknown permission '{p}' (allowed: {})",
                            ALLOWED_PERMISSIONS.join(", ")
                        )));
                    }
                    permissions.insert(p);
                }
            }
            _ => {}
        }
    }

    let final_id = id.unwrap_or_else(|| fallback_id.to_string());
    validate_plugin_id(&final_id)?;

    Ok(PluginHeader {
        id: final_id.clone(),
        name: name.unwrap_or(final_id),
        version: version.unwrap_or_else(|| "0.1.0".to_string()),
        description: description.unwrap_or_else(|| "QuickJS plugin".to_string()),
        permissions,
    })
}

impl PluginHeader {
    pub fn has(&self, permission: &str) -> bool {
        self.permissions.contains(permission)
    }

    pub fn permissions_vec(&self) -> Vec<String> {
        self.permissions.iter().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_header_and_rejects_unknown_permission() {
        let src = r#"
// @id hello-video
// @name Hello Video Info
// @version 1.2.3
// @description Annotates video lookup summaries
// @permissions player_read, storage, ui_toast
globalThis.ytforgePlugin = {};
"#;
        let header = parse_plugin_header("fallback", src).unwrap();
        assert_eq!(header.id, "hello-video");
        assert_eq!(header.name, "Hello Video Info");
        assert!(header.has("player_read"));
        assert!(header.has("storage"));
        assert!(!header.has("http_public"));

        let bad = "// @id bad\n// @permissions root_shell\n";
        assert!(parse_plugin_header("bad", bad).is_err());
    }
}
