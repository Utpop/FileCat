//! 界面偏好：读写 `%APPDATA%\FileCat\gui.json`，与 Python 版共用同一份文件。

use std::fs;
use std::path::PathBuf;

use serde_json::{Map, Value, json};

use crate::backend;

pub const FORBIDDEN: &[&str] = &[
    "api_key",
    "apikey",
    "secret",
    "token",
    "password",
    "credential",
];

pub fn prefs_path() -> PathBuf {
    backend::data_root().join("gui.json")
}

pub fn load() -> Map<String, Value> {
    let path = prefs_path();
    let Ok(text) = fs::read_to_string(&path) else {
        return Map::new();
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(map)) => map
            .into_iter()
            .filter(|(k, _)| {
                let low = k.to_ascii_lowercase();
                !FORBIDDEN.iter().any(|bad| low.contains(bad))
            })
            .collect(),
        _ => Map::new(),
    }
}

pub fn last_root() -> String {
    load()
        .get("last_root")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

pub fn save_last_root(root: &str) {
    save_value("last_root", json!(root));
}

fn save_value(key: &str, value: Value) {
    let mut map = load();
    map.insert(key.into(), value);
    let path = prefs_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string_pretty(&Value::Object(map)) {
        let _ = namecat_core::logs::atomic_write(&path.to_string_lossy(), text.as_bytes());
    }
}

/// 被隐藏的内置预设名（Python PresetDialog 同一 `gui.json.deleted_builtin` 口径）。
pub fn hidden_builtin_presets() -> Vec<String> {
    load()
        .get("deleted_builtin")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

pub fn set_hidden_builtin_presets(names: &[String]) {
    let mut names: Vec<String> = names.to_vec();
    names.sort();
    names.dedup();
    save_value("deleted_builtin", json!(names));
}

pub fn restore_builtin_presets() {
    set_hidden_builtin_presets(&[]);
}
