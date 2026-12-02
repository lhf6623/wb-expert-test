// 读取本地已安装专家（~/.workbuddy/plugins/marketplaces/experts/plugins）。
use std::fs;
use std::path::PathBuf;

use crate::models::ExpertInfo;

fn experts_root() -> Option<PathBuf> {
    let home = std::env::var("USERPROFILE").ok()?;
    Some(PathBuf::from(home).join(".workbuddy").join("plugins").join("marketplaces").join("experts").join("plugins"))
}

fn as_str(value: &serde_json::Value, path: &[&str]) -> String {
    let mut cursor = value;
    for key in path {
        match cursor.get(key) {
            Some(next) => cursor = next,
            None => return String::new(),
        }
    }
    cursor.as_str().unwrap_or("").to_string()
}

pub fn list_experts() -> Vec<ExpertInfo> {
    let Some(root) = experts_root() else { return Vec::new() };
    let Ok(entries) = fs::read_dir(&root) else { return Vec::new() };

    let mut out: Vec<ExpertInfo> = Vec::new();
    for entry in entries.flatten() {
        let plugin_json = entry.path().join(".codebuddy-plugin").join("plugin.json");
        let Ok(raw) = fs::read_to_string(&plugin_json) else { continue };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else { continue };

        let key = entry.file_name().to_string_lossy().to_string();
        let name = {
            let zh = as_str(&value, &["displayName", "zh"]);
            if zh.is_empty() { as_str(&value, &["displayName", "en"]) } else { zh }
        };
        let name = if name.is_empty() { key.clone() } else { name };
        let profession = as_str(&value, &["profession", "zh"]);
        let query = if profession.is_empty() { name.clone() } else { profession.clone() };

        let agent = {
            let explicit = as_str(&value, &["agentName"]);
            if !explicit.is_empty() {
                explicit
            } else {
                value
                    .get("agents")
                    .and_then(|v| v.as_array())
                    .and_then(|arr| arr.first())
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim_end_matches(".md").to_string())
                    .unwrap_or_default()
            }
        };

        let description = {
            let zh = as_str(&value, &["displayDescription", "zh"]);
            if zh.is_empty() { as_str(&value, &["description"]) } else { zh }
        };

        out.push(ExpertInfo {
            key,
            name,
            query,
            en: as_str(&value, &["displayName", "en"]),
            version: as_str(&value, &["version"]),
            profession,
            description: description.chars().take(160).collect(),
            agent,
        });
    }

    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}
