//! 公开数据结构。Python 绑定层只做 JSON 互转，不在这里引入任何 Python 类型。

use serde::{Deserialize, Serialize, Serializer};
use std::path::PathBuf;

/// Windows NTFS 允许含未配对 surrogate 的文件名（非 UTF-8）。
/// `serde_json::to_value` 对 `PathBuf` 默认调用 `to_str()`，遇到这类名字会直接
/// 报错 —— 而 `execute` 是在**文件已搬完、日志已落盘之后**才做 JSON 转换，
/// 一失败 Python 就再也拿不到 `log_path`。这里统一用 `to_string_lossy()` 兜底。
mod path_serde {
    use super::*;
    pub fn path<S: Serializer>(p: &PathBuf, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(&p.to_string_lossy())
    }
    pub fn opt<S: Serializer>(p: &Option<PathBuf>, s: S) -> std::result::Result<S::Ok, S::Error> {
        match p {
            Some(v) => s.serialize_some(&v.to_string_lossy()),
            None => s.serialize_none(),
        }
    }
    pub fn vec<S: Serializer>(p: &[PathBuf], s: S) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::SerializeSeq;
        let mut seq = s.serialize_seq(Some(p.len()))?;
        for v in p {
            seq.serialize_element(&v.to_string_lossy())?;
        }
        seq.end()
    }
}

/// 引擎日志 Schema 版本。结构变化时递增；旧版本仍需可读。
pub const SCHEMA: u32 = 1;
pub const INTERNAL_DIR_NAME: &str = "Extract";
pub const ROLLBACK_DIR_NAME: &str = "Rollback_Log";
pub const BACKUP_SUBDIR: &str = "backups";

/// 搬运方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExtractMode {
    /// 一次到底：所有符合条件的文件直接进目标根目录。
    #[default]
    Flatten,
    /// 逐级上移：每个文件只向直接父目录移动一级（基于扫描时的快照）。
    OneLevel,
}

impl ExtractMode {
    pub fn from_str(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "one_level" | "onelevel" | "level" | "逐级上移" => Self::OneLevel,
            _ => Self::Flatten,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Flatten => "flatten",
            Self::OneLevel => "one_level",
        }
    }
}

/// 同名冲突策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ConflictPolicy {
    #[default]
    Rename,
    Skip,
    Overwrite,
}

impl ConflictPolicy {
    pub fn from_str(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "skip" | "跳过" => Self::Skip,
            "overwrite" | "覆盖" => Self::Overwrite,
            _ => Self::Rename,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rename => "rename",
            Self::Skip => "skip",
            Self::Overwrite => "overwrite",
        }
    }

    pub fn is_dangerous(self) -> bool {
        self == Self::Overwrite
    }
}

/// 提取类型筛选：全部 / 视频 / 图片。
///
/// 反序列化**故意宽容**：认不出的值一律退回「全部」，绝不报错。
/// 选项字典来自 Python 侧的表单状态与历史预设，一个过时的 kind 值不该让整次
/// 扫描抛 ValueError 卡死界面——最坏情况是多提了几种文件，用户看得见、可撤销。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtractKind {
    #[default]
    All,
    Video,
    Image,
}

impl ExtractKind {
    pub fn from_str(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "video" | "视频" => Self::Video,
            "image" | "picture" | "photo" | "图片" => Self::Image,
            _ => Self::All,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Video => "video",
            Self::Image => "image",
        }
    }
}

impl<'de> Deserialize<'de> for ExtractKind {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        Ok(Self::from_str(&raw))
    }
}

/// 文件在计划/执行中的状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FileStatus {
    #[default]
    Pending,
    Ready,
    Renamed,
    Conflict,
    Skip,
    Error,
    Done,
    Stopped,
    DryRun,
}

impl FileStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Ready => "ready",
            Self::Renamed => "renamed",
            Self::Conflict => "conflict",
            Self::Skip => "skip",
            Self::Error => "error",
            Self::Done => "done",
            Self::Stopped => "stopped",
            Self::DryRun => "dry_run",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "待处理",
            Self::Ready => "可执行",
            Self::Renamed => "已改名",
            Self::Conflict => "冲突",
            Self::Skip => "跳过",
            Self::Error => "失败",
            Self::Done => "完成",
            Self::Stopped => "已停止",
            Self::DryRun => "模拟",
        }
    }
}

/// 扫描/执行选项。`max_depth = 0` 表示不限深度。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractOptions {
    /// 目标根目录（也是扫描根目录）。
    pub root: String,
    /// 程序根目录：固定 `Extract/Rollback_Log` 的位置。源码运行 = 项目根，EXE = exe 所在目录。
    pub program_root: String,
    pub mode: ExtractMode,
    pub conflict: ConflictPolicy,
    /// 提取类型：全部 / 视频 / 图片。与 exclude_exts 是两个独立减法，排除优先。
    #[serde(default)]
    pub kind: ExtractKind,
    pub max_depth: usize,
    /// 逗号分隔的排除目录名（忽略大小写与首尾空格）。
    pub exclude_dirs: Vec<String>,
    /// 逗号分隔的排除扩展名（可带点，忽略大小写与首尾空格）。
    pub exclude_exts: Vec<String>,
    pub clean_empty_dirs: bool,
    /// 覆盖策略的用户确认（绑定层必须在真正执行前校验）。
    pub overwrite_confirmed: bool,
}

impl Default for ExtractOptions {
    fn default() -> Self {
        Self {
            root: String::new(),
            program_root: String::new(),
            mode: ExtractMode::Flatten,
            conflict: ConflictPolicy::Rename,
            kind: ExtractKind::All,
            max_depth: 0,
            exclude_dirs: Vec::new(),
            exclude_exts: Vec::new(),
            clean_empty_dirs: false,
            overwrite_confirmed: false,
        }
    }
}

impl ExtractOptions {
    /// 解析逗号分隔列表：`" .TMP, tmp ;bak"` → `[".tmp", "bak"]`。
    pub fn parse_list(text: &str, dotted: bool) -> Vec<String> {
        let mut out = Vec::new();
        for part in text.replace(';', ",").split(',') {
            let mut s = part.trim().to_ascii_lowercase();
            if s.is_empty() {
                continue;
            }
            if dotted && !s.starts_with('.') {
                s.insert(0, '.');
            }
            if !out.contains(&s) {
                out.push(s);
            }
        }
        out
    }

    pub fn normalized_exclude_dirs(&self) -> Vec<String> {
        self.exclude_dirs
            .iter()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect()
    }

    pub fn normalized_exclude_exts(&self) -> Vec<String> {
        self.exclude_exts
            .iter()
            .map(|s| {
                let s = s.trim().to_ascii_lowercase();
                if s.starts_with('.') {
                    s
                } else {
                    format!(".{s}")
                }
            })
            .filter(|s| s.len() > 1)
            .collect()
    }
}

/// 扫描得到的一个文件条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScannedFile {
    /// 绝对路径。
    #[serde(serialize_with = "path_serde::path")]
    pub source: PathBuf,
    pub name: String,
    /// 来源目录（绝对路径）。
    #[serde(serialize_with = "path_serde::path")]
    pub source_dir: PathBuf,
    /// 相对目标根目录的深度：根目录下为 1。
    pub depth: usize,
    pub size: u64,
}

/// 计划项：预览表的一行，也是执行与 CSV 的唯一依据。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanItem {
    pub index: usize,
    pub name: String,
    #[serde(serialize_with = "path_serde::path")]
    pub source: PathBuf,
    #[serde(serialize_with = "path_serde::path")]
    pub source_dir: PathBuf,
    /// 预计/实际目标路径。
    #[serde(serialize_with = "path_serde::path")]
    pub target: PathBuf,
    /// 目标所在目录（分组用）。
    #[serde(serialize_with = "path_serde::path")]
    pub target_dir: PathBuf,
    pub size: u64,
    pub depth: usize,
    pub status: FileStatus,
    /// 状态说明 / 错误信息。
    pub message: String,
    /// 是否自动改名（保留双方）。
    pub renamed: bool,
    /// 是否发生覆盖（目标原文件已备份）。
    pub overwritten: bool,
    /// 覆盖前的备份路径（相对 `Rollback_Log`）。
    #[serde(serialize_with = "path_serde::opt")]
    pub backup: Option<PathBuf>,
}

impl PlanItem {
    pub fn status_text(&self) -> &'static str {
        self.status.label()
    }
}

/// 一次扫描的完整计划。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ExtractPlan {
    #[serde(serialize_with = "path_serde::path")]
    pub root: PathBuf,
    pub mode: ExtractMode,
    pub conflict: ConflictPolicy,
    /// 以下选项决定计划包含哪些条目/目标，执行前必须与当前选项逐一一致。
    #[serde(default)]
    pub kind: ExtractKind,
    #[serde(default)]
    pub exclude_dirs: Vec<String>,
    #[serde(default)]
    pub exclude_exts: Vec<String>,
    #[serde(default)]
    pub clean_empty_dirs: bool,
    pub max_depth: usize,
    pub items: Vec<PlanItem>,
    /// 扫描范围内的普通目录快照（绝对路径，最深优先）。执行时只从这里
    /// 挑选本次成功搬走文件的祖先，既有空目录本身不会自动成为清理对象。
    #[serde(serialize_with = "path_serde::vec")]
    pub empty_dir_candidates: Vec<PathBuf>,
    pub scanned_count: usize,
    pub excluded_count: usize,
    /// 被「提取类型」筛掉的条目数。与 excluded_count 分开：目录/扩展名排除是
    /// 用户显式写的减法，类型筛选是模式选择，混在一起会让状态条说不清楚。
    #[serde(default)]
    pub kind_excluded_count: usize,
    pub error_count: usize,
}

impl ExtractPlan {
    pub fn stats(&self) -> PlanStats {
        let mut s = PlanStats::default();
        for it in &self.items {
            match it.status {
                FileStatus::Pending | FileStatus::Ready | FileStatus::DryRun => s.pending += 1,
                FileStatus::Done => s.done += 1,
                FileStatus::Skip | FileStatus::Stopped => s.skipped += 1,
                FileStatus::Conflict => s.conflict += 1,
                FileStatus::Error => s.error += 1,
                FileStatus::Renamed => s.renamed += 1,
            }
        }
        s.total = self.items.len();
        s
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanStats {
    pub total: usize,
    pub pending: usize,
    pub done: usize,
    pub skipped: usize,
    pub conflict: usize,
    pub error: usize,
    pub renamed: usize,
}

/// 单次执行结果。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecResult {
    pub dry_run: bool,
    pub started: usize,
    pub completed: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub skipped: usize,
    pub stopped: bool,
    pub cleaned_dirs: usize,
    /// 本次操作唯一 ID；模拟运行为空。
    pub operation_id: String,
    /// 撤销日志绝对路径；模拟运行为空。
    #[serde(serialize_with = "path_serde::opt")]
    pub log_path: Option<PathBuf>,
    pub items: Vec<PlanItem>,
    #[serde(serialize_with = "path_serde::vec")]
    pub cleaned: Vec<PathBuf>,
    pub errors: Vec<String>,
}

/// 撤销日志中一条文件的记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollbackEntry {
    /// 执行成功的项在 `items` 里的下标。
    pub index: usize,
    #[serde(serialize_with = "path_serde::path")]
    pub source: PathBuf,
    #[serde(serialize_with = "path_serde::path")]
    pub target: PathBuf,
    pub size: u64,
    pub status: FileStatus,
    pub message: String,
    pub renamed: bool,
    pub overwritten: bool,
    /// 覆盖前原目标文件的备份（相对日志目录）。
    #[serde(serialize_with = "path_serde::opt")]
    pub backup: Option<PathBuf>,
    /// 执行时源文件的 mtime（Windows 100ns ticks，UTC），用于撤销前判断是否被改动。
    pub source_mtime: i64,
    /// 执行后目标文件的 mtime，用于检查目标是否被用户后续修改。
    pub target_mtime: i64,
}

/// 目录清理记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanedDir {
    #[serde(serialize_with = "path_serde::path")]
    pub path: PathBuf,
    /// 相对日志目录的备份（目录本身不备份，只记结构）。
    pub relative: String,
}

/// 撤销状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RollbackState {
    #[default]
    Active,
    Partial,
    Undone,
}

/// 撤销日志文件（schema 版本化）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollbackLog {
    pub schema: u32,
    pub app: String,
    pub operation_id: String,
    pub time: String,
    #[serde(serialize_with = "path_serde::path")]
    pub root: PathBuf,
    pub mode: ExtractMode,
    pub conflict: ConflictPolicy,
    pub dry_run: bool,
    pub result: String,
    pub state: RollbackState,
    pub entries: Vec<RollbackEntry>,
    pub cleaned_dirs: Vec<CleanedDir>,
    pub errors: Vec<String>,
}

/// 撤销结果。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UndoResult {
    pub operation_id: String,
    pub succeeded: usize,
    pub failed: usize,
    pub skipped: usize,
    pub restored_dirs: usize,
    pub errors: Vec<String>,
    /// 是否可以把日志标记为已撤销（无失败、无跳过时才允许）。
    pub complete: bool,
}

/// 进度回调接口：绑定层实现，跨线程由 `Arc` 共享。
pub trait Progress: Send + Sync {
    fn on_progress(&self, current: usize, total: usize, message: &str);
}

/// 空进度实现（测试与无回调场景）。
pub struct NoProgress;
impl Progress for NoProgress {
    fn on_progress(&self, _current: usize, _total: usize, _message: &str) {}
}

/// 停止标志：执行循环在**每个文件之间**检查，保证当前文件操作完整结束。
#[derive(Debug, Default)]
pub struct StopFlag(std::sync::atomic::AtomicBool);

impl StopFlag {
    pub fn new() -> Self {
        Self(std::sync::atomic::AtomicBool::new(false))
    }

    pub fn stop(&self) {
        self.0.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn is_stopped(&self) -> bool {
        self.0.load(std::sync::atomic::Ordering::SeqCst)
    }

    pub fn reset(&self) {
        self.0.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

/// 引擎错误。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("IO 错误：{0}")]
    Io(#[from] std::io::Error),
    #[error("参数错误：{0}")]
    Invalid(&'static str),
    #[error("路径错误：{0}")]
    Path(String),
    #[error("日志错误：{0}")]
    Log(String),
    #[error("数据错误：{0}")]
    Json(String),
}

impl Error {
    pub fn io(msg: impl Into<String>) -> Self {
        Self::Io(std::io::Error::other(msg.into()))
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_stats_counts_statuses() {
        let mut p = ExtractPlan::default();
        p.items.push(PlanItem {
            index: 0,
            name: "a".into(),
            source: PathBuf::from("a"),
            source_dir: PathBuf::from("."),
            target: PathBuf::from("a"),
            target_dir: PathBuf::from("."),
            size: 1,
            depth: 1,
            status: FileStatus::Ready,
            message: String::new(),
            renamed: false,
            overwritten: false,
            backup: None,
        });
        assert_eq!(p.stats().total, 1);
        assert_eq!(p.stats().pending, 1);
    }

    /// Windows 上 NTFS 允许含未配对 surrogate 的文件名。默认 PathBuf 序列化
    /// 会因 to_str()==None 直接报错，而 execute 是在文件搬完之后才做 JSON
    /// 转换的 —— 一失败 Python 就再也拿不到 log_path。这里钉死 lossy 兜底。
    #[cfg(windows)]
    #[test]
    fn non_utf8_paths_serialize_without_error() {
        use std::os::windows::ffi::OsStringExt;
        let bad = PathBuf::from(std::ffi::OsString::from_wide(&[0xD800, b'x' as u16]));
        let item = PlanItem {
            index: 0,
            name: "x".into(),
            source: bad.clone(),
            source_dir: bad.clone(),
            target: bad.clone(),
            target_dir: bad.clone(),
            size: 1,
            depth: 1,
            status: FileStatus::Ready,
            message: String::new(),
            renamed: false,
            overwritten: false,
            backup: Some(bad.clone()),
        };
        let mut plan = ExtractPlan::default();
        plan.root = bad.clone();
        plan.empty_dir_candidates.push(bad.clone());
        plan.items.push(item);
        let result = ExecResult {
            log_path: Some(bad.clone()),
            cleaned: vec![bad.clone()],
            ..Default::default()
        };
        // 任何一处都不能再抛 "path contains invalid UTF-8"
        assert!(serde_json::to_string(&plan).is_ok());
        assert!(serde_json::to_string(&result).is_ok());
        let entry = RollbackEntry {
            index: 0,
            source: bad.clone(),
            target: bad.clone(),
            size: 1,
            status: FileStatus::Done,
            message: String::new(),
            renamed: false,
            overwritten: false,
            backup: Some(bad.clone()),
            source_mtime: 0,
            target_mtime: 0,
        };
        assert!(serde_json::to_string(&entry).is_ok());
    }
}
