//! 执行记录读取：合并重命名撤销日志与文件提取回滚日志，排序与结果口径对齐 Python 版。

use std::path::Path;

use namecat_core::logs as rename_logs;
use namecat_extract_core::model::{RollbackLog, RollbackState};
use namecat_extract_core::rollback as extract_logs;
use serde_json::Value;

use crate::backend;
use crate::theme::{ERR, INFO, OK, T2, WARN};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordKind {
    Rename,
    Extract,
}

#[derive(Clone, Debug)]
pub struct HistoryRow {
    pub kind: RecordKind,
    pub path: String,
    pub name: String,
    pub time: String,
    pub root: String,
    pub count: usize,
    pub result_text: String,
    pub result_color: u32,
    pub can_undo: bool,
}

pub fn load_rows(root_filter: &str) -> Vec<HistoryRow> {
    let mut rows = Vec::new();
    let wanted = root_filter.trim();
    let wanted_cmp = wanted.to_ascii_lowercase();

    let dir = backend::rename_log_dir();
    let dir_str = dir.to_string_lossy().into_owned();
    for path in rename_logs::list_logs(&dir_str, "") {
        let Ok(data) = rename_logs::load_log(&path) else {
            continue;
        };
        let Some(obj) = data.as_object() else {
            continue;
        };
        let root = obj
            .get("root")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if !wanted.is_empty() && root.to_ascii_lowercase() != wanted_cmp {
            continue;
        }
        let pairs = rename_logs::log_pairs(&data);
        let summary = obj.get("summary").cloned().unwrap_or(Value::Null);
        let exec = obj.get("exec").cloned().unwrap_or(Value::Null);
        let (text, color) = rename_result(&summary, &exec);
        rows.push(HistoryRow {
            kind: RecordKind::Rename,
            name: Path::new(&path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            path,
            time: obj
                .get("time")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            root,
            count: pairs.len(),
            result_text: text,
            result_color: color,
            can_undo: !pairs.is_empty(),
        });
    }

    let program_root = backend::data_root_string();
    for (path, log) in extract_logs::list_logs(&program_root) {
        let root = log.root.to_string_lossy().into_owned();
        if !wanted.is_empty() && root.to_ascii_lowercase() != wanted_cmp {
            continue;
        }
        let (text, color) = extract_result(&log);
        let can_undo = log.state != RollbackState::Undone && !log.entries.is_empty();
        rows.push(HistoryRow {
            kind: RecordKind::Extract,
            name: path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            path: path.to_string_lossy().into_owned(),
            time: log.time.clone(),
            root,
            count: log.entries.len(),
            result_text: text,
            result_color: color,
            can_undo,
        });
    }
    rows.sort_by(|a, b| b.time.cmp(&a.time));
    rows
}

#[derive(Clone, Debug)]
pub struct HistoryFileDetail {
    pub from: String,
    pub to: String,
    pub status: String,
    pub note: String,
}

/// 展开某条记录时读取其日志里的文件明细；损坏/缺失返回空列表，不影响其它行。
pub fn load_details(row: &HistoryRow) -> Vec<HistoryFileDetail> {
    match row.kind {
        RecordKind::Rename => {
            let Ok(data) = rename_logs::load_log(&row.path) else {
                return Vec::new();
            };
            rename_logs::log_pairs(&data)
                .into_iter()
                .map(|(from, to)| HistoryFileDetail {
                    from,
                    to,
                    status: "已重命名".into(),
                    note: String::new(),
                })
                .collect()
        }
        RecordKind::Extract => {
            let Ok(text) = std::fs::read_to_string(&row.path) else {
                return Vec::new();
            };
            let Ok(log) = serde_json::from_str::<RollbackLog>(&text) else {
                return Vec::new();
            };
            log.entries
                .into_iter()
                .map(|entry| HistoryFileDetail {
                    from: entry.source.to_string_lossy().into_owned(),
                    to: entry.target.to_string_lossy().into_owned(),
                    status: entry.status.label().to_string(),
                    note: entry.message,
                })
                .collect()
        }
    }
}

fn rename_result(summary: &Value, exec: &Value) -> (String, u32) {
    if let Some(obj) = exec.as_object() {
        if obj.contains_key("done") || obj.contains_key("failed") {
            let done = obj.get("done").and_then(Value::as_u64).unwrap_or(0);
            let failed = obj.get("failed").and_then(Value::as_u64).unwrap_or(0);
            return if failed > 0 {
                (format!("失败 {failed}"), ERR)
            } else {
                let _ = done;
                ("成功".into(), OK)
            };
        }
    }
    let s = summary.as_object();
    let get = |key: &str| {
        s.and_then(|m| m.get(key))
            .and_then(Value::as_u64)
            .unwrap_or(0)
    };
    let ok_n = get("ok");
    let bad_n = get("error") + get("conflict");
    if ok_n == 0 && bad_n == 0 {
        return ("无统计信息".into(), T2);
    }
    if bad_n > 0 {
        (format!("失败 {bad_n}"), ERR)
    } else {
        ("成功".into(), OK)
    }
}

fn extract_result(log: &RollbackLog) -> (String, u32) {
    let result = log.result.as_str();
    if let Some(tail) = result.strip_prefix("completed_with_errors") {
        let counts = tail.split_once(':').map(|(_, rest)| rest).unwrap_or("");
        let failed = counts
            .split_once('/')
            .and_then(|(_, right)| right.parse::<u64>().ok())
            .unwrap_or(0);
        return (format!("失败 {failed}"), ERR);
    }
    match result {
        "completed" => {
            if log.state == RollbackState::Undone {
                ("已撤销".into(), T2)
            } else {
                ("成功".into(), OK)
            }
        }
        "stopped" => ("已停止".into(), WARN),
        "undone" => ("已撤销".into(), T2),
        other if other.starts_with("undo_partial") => ("部分撤销".into(), WARN),
        "running" => {
            if extract_logs::is_active(&log.operation_id) {
                ("执行中".into(), INFO)
            } else {
                ("异常中断（可恢复）".into(), WARN)
            }
        }
        "" => {
            if log.state == RollbackState::Partial {
                ("部分完成".into(), WARN)
            } else {
                ("无统计信息".into(), T2)
            }
        }
        other => {
            if log.state == RollbackState::Partial {
                ("部分完成".into(), WARN)
            } else {
                (other.to_string(), T2)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rename_result_uses_real_exec_counts_when_present() {
        assert_eq!(
            rename_result(&json!({"ok": 9}), &json!({"done": 4, "failed": 0})),
            ("成功".to_string(), OK)
        );
        assert_eq!(
            rename_result(&json!({"ok": 9}), &json!({"done": 4, "failed": 2})),
            ("失败 2".to_string(), ERR)
        );
        assert_eq!(
            rename_result(&json!({"ok": 5, "error": 1, "conflict": 2}), &json!({})),
            ("失败 3".to_string(), ERR)
        );
        assert_eq!(
            rename_result(&json!({}), &json!({})),
            ("无统计信息".to_string(), T2)
        );
    }

    #[test]
    fn rename_detail_reads_pairs_and_bad_log_falls_back_empty() {
        let base = std::env::temp_dir().join(format!("filecat_gpui_hist_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).expect("temp");
        let path = base.join("rename_detail.json");
        std::fs::write(
            &path,
            r#"{"pairs":[{"old":"C:\\old\\a.txt","new":"C:\\new\\b.txt"},{"old":"","new":"bad"}]}"#,
        )
        .expect("write");
        let row = HistoryRow {
            kind: RecordKind::Rename,
            path: path.to_string_lossy().into_owned(),
            name: "rename_detail.json".into(),
            time: String::new(),
            root: String::new(),
            count: 1,
            result_text: String::new(),
            result_color: T2,
            can_undo: true,
        };
        let details = load_details(&row);
        assert_eq!(details.len(), 1);
        assert_eq!(details[0].from, r"C:\old\a.txt");
        assert_eq!(details[0].to, r"C:\new\b.txt");
        std::fs::write(&path, b"{broken").expect("write bad");
        assert!(load_details(&row).is_empty());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn extract_detail_reads_entries_status_and_message() {
        use namecat_extract_core::model::{ConflictPolicy, ExtractMode, RollbackEntry};
        let base = std::env::temp_dir().join(format!("filecat_gpui_xhist_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).expect("temp");
        let log = RollbackLog {
            schema: 1,
            app: "FileCat".into(),
            operation_id: "op-test".into(),
            time: "2026-01-01 00:00:00".into(),
            root: std::path::PathBuf::from(r"C:\target"),
            mode: ExtractMode::Flatten,
            conflict: ConflictPolicy::Rename,
            dry_run: false,
            result: "completed".into(),
            state: RollbackState::Active,
            entries: vec![RollbackEntry {
                index: 0,
                source: std::path::PathBuf::from(r"C:\target\sub\a.txt"),
                target: std::path::PathBuf::from(r"C:\target\a.txt"),
                size: 3,
                status: namecat_extract_core::model::FileStatus::Done,
                message: "已移动".into(),
                renamed: false,
                overwritten: false,
                backup: None,
                source_mtime: 0,
                target_mtime: 0,
            }],
            cleaned_dirs: Vec::new(),
            errors: Vec::new(),
        };
        let path = base.join("rollback_detail.json");
        std::fs::write(&path, serde_json::to_string(&log).expect("json")).expect("write");
        let row = HistoryRow {
            kind: RecordKind::Extract,
            path: path.to_string_lossy().into_owned(),
            name: "rollback_detail.json".into(),
            time: log.time.clone(),
            root: r"C:\target".into(),
            count: 1,
            result_text: String::new(),
            result_color: OK,
            can_undo: true,
        };
        let details = load_details(&row);
        assert_eq!(details.len(), 1);
        assert_eq!(details[0].from, r"C:\target\sub\a.txt");
        assert_eq!(details[0].to, r"C:\target\a.txt");
        assert_eq!(details[0].status, "完成");
        assert_eq!(details[0].note, "已移动");
        let _ = std::fs::remove_dir_all(&base);
    }
}
