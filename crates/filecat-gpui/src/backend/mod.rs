//! 纯 Rust 后端桥：直接调用 `namecat-core` / `namecat-extract-core`，不再经过 Python。

pub mod history;
pub mod llm_client;
pub mod llm_transport;
pub mod prefs;
pub mod rename;

use std::path::PathBuf;

/// 用户数据根：`NAMECAT_LOG_DIR` 优先，否则 `%APPDATA%\FileCat`。
pub fn data_root() -> PathBuf {
    if let Some(value) = std::env::var_os("NAMECAT_LOG_DIR") {
        if !value.is_empty() {
            return PathBuf::from(value);
        }
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return PathBuf::from(appdata).join("FileCat");
    }
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        return PathBuf::from(profile)
            .join("AppData")
            .join("Roaming")
            .join("FileCat");
    }
    PathBuf::from(".filecat")
}

pub fn data_root_string() -> String {
    data_root().to_string_lossy().into_owned()
}

pub fn rename_log_dir() -> PathBuf {
    if let Some(value) = std::env::var_os("NAMECAT_LOG_DIR") {
        if !value.is_empty() {
            return PathBuf::from(value);
        }
    }
    data_root().join(namecat_core::consts::BACKUP_DIR_NAME)
}
