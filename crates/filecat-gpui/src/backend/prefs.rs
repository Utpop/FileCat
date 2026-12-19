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
    let mut map = load();
    map.insert("last_root".into(), json!(root));
    let path = prefs_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string_pretty(&Value::Object(map)) {
        let _ = fs::write(path, text);
    }
}
