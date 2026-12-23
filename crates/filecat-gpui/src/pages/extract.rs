//! 文件提取页（纯 Rust GPUI）：直接调用 `namecat-extract-core` 生成计划与模拟执行。

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, ExternalPaths, ListAlignment, ListState, SharedString,
    Window, div, list, px, relative, rgb,
};

use namecat_extract_core::execute;
use namecat_extract_core::model::{
    ConflictPolicy, ExecResult, ExtractKind, ExtractMode, ExtractOptions, ExtractPlan, FileStatus,
    NoProgress, PlanItem, Progress, StopFlag,
};
use namecat_extract_core::plan;
use namecat_extract_core::rollback;

use crate::app::FileCatApp;
use crate::dropdown::DropdownItem;
use crate::input::TextInput;
use crate::theme::*;
use crate::widgets::*;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

struct ProgressState {
    current: AtomicUsize,
    total: AtomicUsize,
    message: Mutex<String>,
    result: Mutex<Option<Result<ExecResult, String>>>,
}

struct UiProgress(Arc<ProgressState>);

impl Progress for UiProgress {
    fn on_progress(&self, current: usize, total: usize, message: &str) {
        self.0.current.store(current, Ordering::SeqCst);
        self.0.total.store(total, Ordering::SeqCst);
        if let Ok(mut m) = self.0.message.lock() {
            *m = message.to_string();
        }
    }
}

pub const MODES: [(&str, &str); 2] = [("flatten", "一次到底"), ("one_level", "逐级上移")];
pub const POLICIES: [(&str, &str); 3] = [
    ("rename", "自动改名"),
    ("skip", "跳过"),
    ("overwrite", "覆盖（危险）"),
];
pub const DEPTHS: [(&str, &str); 9] = [
    ("0", "不限深度"),
    ("1", "1 层"),
    ("2", "2 层"),
    ("3", "3 层"),
    ("4", "4 层"),
    ("5", "5 层"),
    ("6", "6 层"),
    ("8", "8 层"),
    ("10", "10 层"),
];
pub const KINDS: [(&str, &str); 3] = [("all", "全部"), ("video", "视频"), ("image", "图片")];

/// 虚拟提取表的条目：分组标题与文件行分别保持原有 28/30px 高度，只有进入
/// 可视窗口的条目才会被实例化为 GPUI 元素。
#[derive(Debug, PartialEq, Eq)]
enum ExtractListEntry {
    Group {
        group: String,
        count: usize,
        collapsed: bool,
    },
    Row {
        index: usize,
        values: [String; 7],
        color: u32,
    },
}

/// 提取清单的分组键：目标所在目录（同一目标文件夹的条目必须归入同一组）。
fn extract_group_key(item: &PlanItem) -> String {
    item.target_dir.to_string_lossy().into_owned()
}

/// 与筛选框一致的关键词匹配：文件名 / 来源目录 / 原位置 / 目标位置 / 状态 / 说明。
fn extract_item_matches(item: &PlanItem, query: &str) -> bool {
    query.is_empty()
        || format!(
            "{} {} {} {} {} {}",
            item.name,
            item.source_dir.to_string_lossy(),
            item.source.to_string_lossy(),
            item.target.to_string_lossy(),
            item.status.label(),
            item.message
        )
        .to_lowercase()
        .contains(query)
}

/// 按目标文件夹把筛选后的条目归组：组间按首次出现顺序，组内保持原顺序。
/// 同一个目标目录即使中间夹着其它目录的条目，也只生成一个组标题。
fn grouped_visible_items<'a>(
    items: &'a [PlanItem],
    query: &str,
) -> Vec<(String, Vec<(usize, &'a PlanItem)>)> {
    let mut groups: Vec<(String, Vec<(usize, &'a PlanItem)>)> = Vec::new();
    let mut group_index: HashMap<String, usize> = HashMap::new();
    for (index, item) in items.iter().enumerate() {
        if !extract_item_matches(item, query) {
            continue;
        }
        let key = extract_group_key(item);
        match group_index.get(&key) {
            Some(&idx) => groups[idx].1.push((index, item)),
            None => {
                group_index.insert(key.clone(), groups.len());
                groups.push((key, vec![(index, item)]));
            }
        }
    }
    groups
}

/// 当前筛选视图下实际显示的组名（去重）。折叠/展开按钮只作用于这些组。
fn visible_group_names(items: &[PlanItem], query: &str) -> Vec<String> {
    grouped_visible_items(items, query)
        .into_iter()
        .map(|(group, _)| group)
        .collect()
}

fn can_collapse_all(collapsed: &HashSet<String>, groups: &[String]) -> bool {
    groups.iter().any(|group| !collapsed.contains(group))
}

fn can_expand_all(collapsed: &HashSet<String>, groups: &[String]) -> bool {
    groups.iter().any(|group| collapsed.contains(group))
}

/// 将分好组的可见条目展开为虚拟列表条目：每组一个组标题，折叠组只保留标题。
fn build_extract_entries(
    groups: &[(String, Vec<(usize, &PlanItem)>)],
    collapsed_groups: &HashSet<String>,
) -> Vec<ExtractListEntry> {
    let mut entries = Vec::new();
    for (group, group_items) in groups {
        let collapsed = collapsed_groups.contains(group);
        entries.push(ExtractListEntry::Group {
            group: group.clone(),
            count: group_items.len(),
            collapsed,
        });
        if collapsed {
            continue;
        }
        for (index, it) in group_items {
            let target = it.target.to_string_lossy();
            let source_dir = it.source_dir.to_string_lossy();
            let source = it.source.to_string_lossy();
            entries.push(ExtractListEntry::Row {
                index: *index,
                color: status_color(it.status),
                values: [
                    it.name.clone(),
                    source_dir.into_owned(),
                    source.into_owned(),
                    target.into_owned(),
                    human_size(it.size),
                    it.status.label().to_string(),
                    if it.message.is_empty() {
                        it.status.label().to_string()
                    } else {
                        it.message.clone()
                    },
                ],
            });
        }
    }
    entries
}

pub struct ExtractPage {
    pub root: String,
    pub kind_idx: usize,
    pub mode_idx: usize,
    pub depth_idx: usize,
    pub conflict_idx: usize,
    pub clean_empty_dirs: bool,
    pub exclude_dirs: String,
    pub exclude_exts: String,
    pub exclude_dirs_input: Entity<TextInput>,
    pub exclude_exts_input: Entity<TextInput>,
    pub filter_input: Entity<TextInput>,
    pub collapsed_groups: std::collections::HashSet<String>,
    pub plan: Option<ExtractPlan>,
    pub options: Option<ExtractOptions>,
    pub items: Vec<PlanItem>,
    pub stats_total: usize,
    pub stats_pending: usize,
    pub stats_done: usize,
    pub stats_skipped: usize,
    pub stats_conflict: usize,
    pub stats_error: usize,
    pub status_text: String,
    pub status_color: u32,
    pub progress_label: String,
    pub running: bool,
    pub scanning: bool,
    pub dry_running: bool,
    pub task_generation: u64,
    pub progress_current: usize,
    pub progress_total: usize,
    pub progress_detail: String,
    pub stop_flag: Option<Arc<StopFlag>>,
    pub run_started: Option<std::time::Instant>,
    pub rows_scroll: ListState,
    pub rows_cache_key: std::cell::Cell<u64>,
}

impl ExtractPage {
    pub fn new(cx: &mut Context<FileCatApp>) -> Self {
        Self {
            root: String::new(),
            kind_idx: 0,
            mode_idx: 0,
            depth_idx: 0,
            conflict_idx: 0,
            clean_empty_dirs: true,
            exclude_dirs: String::new(),
            exclude_exts: String::new(),
            exclude_dirs_input: cx.new(|cx| {
                TextInput::new(
                    cx,
                    "",
                    "排除目录名，逗号分隔，如 node_modules, .git",
                    250.0,
                    32.0,
                    12.0,
                )
            }),
            exclude_exts_input: cx.new(|cx| {
                TextInput::new(
                    cx,
                    "",
                    "排除扩展名，逗号分隔，如 .tmp, .log",
                    250.0,
                    32.0,
                    12.0,
                )
            }),
            filter_input: cx.new(|cx| {
                TextInput::new(cx, "", "筛选文件名 / 路径 / 状态…", 0.0, 28.0, 12.0)
                    .flexible_framed()
            }),
            collapsed_groups: std::collections::HashSet::new(),
            plan: None,
            options: None,
            items: Vec::new(),
            stats_total: 0,
            stats_pending: 0,
            stats_done: 0,
            stats_skipped: 0,
            stats_conflict: 0,
            stats_error: 0,
            status_text: "就绪".into(),
            status_color: T2,
            progress_label: "就绪".into(),
            running: false,
            scanning: false,
            dry_running: false,
            task_generation: 0,
            progress_current: 0,
            progress_total: 0,
            progress_detail: String::new(),
            stop_flag: None,
            run_started: None,
            rows_scroll: ListState::new(0, ListAlignment::Top, px(210.0)),
            rows_cache_key: std::cell::Cell::new(0),
        }
    }

    pub fn build_options(&self) -> ExtractOptions {
        ExtractOptions {
            root: self.root.trim().to_string(),
            program_root: crate::backend::data_root_string(),
            mode: ExtractMode::from_str(MODES[self.mode_idx].0),
            conflict: ConflictPolicy::from_str(POLICIES[self.conflict_idx].0),
            kind: ExtractKind::from_str(KINDS[self.kind_idx].0),
            max_depth: DEPTHS[self.depth_idx].0.parse().unwrap_or(0),
            exclude_dirs: ExtractOptions::parse_list(&self.exclude_dirs, false),
            exclude_exts: ExtractOptions::parse_list(&self.exclude_exts, true),
            clean_empty_dirs: self.clean_empty_dirs,
            overwrite_confirmed: false,
        }
    }

    fn apply_stats(&mut self, plan: &ExtractPlan) {
        let s = plan.stats();
        self.stats_total = s.total;
        self.stats_pending = s.pending;
        self.stats_done = s.done;
        self.stats_skipped = s.skipped;
        self.stats_conflict = s.conflict;
        self.stats_error = s.error;
    }

    /// 新清单只保留仍存在的目标文件夹的折叠状态，避免已不存在的旧分组残留。
    fn prune_collapsed_groups(&mut self) {
        if self.collapsed_groups.is_empty() {
            return;
        }
        let alive: HashSet<String> = self.items.iter().map(extract_group_key).collect();
        self.collapsed_groups.retain(|group| alive.contains(group));
    }

    /// 扫描选项改变后旧计划不再代表当前设置：清空计划/清单/统计，等待用户重新扫描。
    /// 防止例如预览时是“自动改名”，改成“覆盖”后仍执行旧计划里的改名目标。
    pub fn invalidate_plan(&mut self, message: &str) {
        if self.running {
            return;
        }
        self.task_generation = self.task_generation.wrapping_add(1);
        self.scanning = false;
        self.dry_running = false;
        self.plan = None;
        self.options = None;
        self.items.clear();
        self.collapsed_groups.clear();
        self.stats_total = 0;
        self.stats_pending = 0;
        self.stats_done = 0;
        self.stats_skipped = 0;
        self.stats_conflict = 0;
        self.stats_error = 0;
        self.progress_current = 0;
        self.progress_total = 0;
        self.progress_detail.clear();
        self.progress_label = "就绪".into();
        self.status_text = message.into();
        self.status_color = WARN;
    }

    pub fn scan(&mut self, cx: &mut Context<FileCatApp>) {
        if self.running || self.dry_running {
            return;
        }
        self.exclude_dirs = self.exclude_dirs_input.read(cx).text();
        self.exclude_exts = self.exclude_exts_input.read(cx).text();
        let opts = self.build_options();
        if opts.root.is_empty() {
            self.status_text = "请先选择或输入目标文件夹".into();
            self.status_color = ERR;
            cx.notify();
            return;
        }
        self.task_generation = self.task_generation.wrapping_add(1);
        let generation = self.task_generation;
        self.scanning = true;
        self.dry_running = false;
        self.plan = None;
        self.options = None;
        self.status_text = "正在后台扫描并生成计划…".into();
        self.status_color = INFO;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let opts_thread = opts.clone();
            let result = cx
                .background_executor()
                .spawn(async move { plan::build_plan(&opts_thread).map_err(|e| e.to_string()) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.extract.task_generation != generation || this.extract.running {
                    return;
                }
                this.extract.scanning = false;
                match result {
                    Ok(p) => {
                        this.extract.apply_stats(&p);
                        this.extract.items = p.items.clone();
                        this.extract.prune_collapsed_groups();
                        this.extract.progress_label =
                            format!("已生成 {} 项", this.extract.stats_total);
                        this.extract.status_text =
                            format!("已扫描 {} 项", this.extract.stats_total);
                        this.extract.status_color = OK;
                        this.extract.plan = Some(p);
                        this.extract.options = Some(opts);
                    }
                    Err(err) => {
                        this.extract.status_text = format!("扫描失败：{err}");
                        this.extract.status_color = ERR;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn dry_run(&mut self, cx: &mut Context<FileCatApp>) {
        if self.running || self.scanning || self.dry_running {
            return;
        }
        let (Some(opts), Some(plan)) = (self.options.as_ref(), self.plan.as_ref()) else {
            return;
        };
        let opts = opts.clone();
        let plan = plan.clone();
        self.task_generation = self.task_generation.wrapping_add(1);
        let generation = self.task_generation;
        self.dry_running = true;
        self.status_text = "正在后台模拟运行…".into();
        self.status_color = INFO;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let stop = StopFlag::new();
                    execute::execute(&opts, &plan, true, &stop, &NoProgress)
                        .map_err(|e| e.to_string())
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.extract.task_generation != generation || this.extract.running {
                    return;
                }
                this.extract.dry_running = false;
                match result {
                    Ok(result) => {
                        this.extract.items = result.items.clone();
                        this.extract.prune_collapsed_groups();
                        this.extract.stats_done = result.succeeded;
                        this.extract.stats_skipped = result.skipped;
                        this.extract.stats_error = result.failed;
                        let text = format!(
                            "模拟完成：成功 {} · 跳过 {} · 失败 {}",
                            result.succeeded, result.skipped, result.failed
                        );
                        this.extract.progress_label = text.clone();
                        this.extract.status_text = text;
                        this.extract.status_color = OK;
                    }
                    Err(err) => {
                        this.extract.status_text = format!("模拟运行失败：{err}");
                        this.extract.status_color = ERR;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// 后台真正执行提取：严格复用已生成的 plan；每 80ms 轮询真实进度，可随时停止。
    pub fn start_real(
        &mut self,
        overwrite_confirmed: bool,
        cx: &mut Context<FileCatApp>,
    ) -> Result<(), String> {
        if self.running || self.scanning || self.dry_running {
            return Err("已有提取任务正在运行".into());
        }
        let (Some(mut opts), Some(plan)) = (self.options.clone(), self.plan.clone()) else {
            return Err("还没有生成计划，无法执行".into());
        };
        if opts.conflict.is_dangerous() && !overwrite_confirmed {
            return Err("覆盖策略会替换同名文件，需要先确认".into());
        }
        opts.overwrite_confirmed = overwrite_confirmed;
        let stop = Arc::new(StopFlag::new());
        self.stop_flag = Some(stop.clone());
        self.task_generation = self.task_generation.wrapping_add(1);
        self.scanning = false;
        self.dry_running = false;
        self.running = true;
        self.run_started = Some(std::time::Instant::now());
        let total = plan.items.len();
        self.progress_current = 0;
        self.progress_total = total;
        self.progress_detail = "正在准备后台任务…".into();
        self.progress_label = format!("0 / {total} · 正在准备后台任务…");
        self.status_text = "正在后台执行提取…".into();
        self.status_color = INFO;
        self.plan = None;
        self.options = None;
        let shared = Arc::new(ProgressState {
            current: AtomicUsize::new(0),
            total: AtomicUsize::new(total),
            message: Mutex::new(String::new()),
            result: Mutex::new(None),
        });
        let shared_thread = shared.clone();
        let progress = UiProgress(shared.clone());
        let stop_thread = stop.clone();
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                execute::execute(&opts, &plan, false, stop_thread.as_ref(), &progress)
                    .map_err(|err| err.to_string())
            }))
            .unwrap_or_else(|_| Err("后台提取线程异常退出".into()));
            if let Ok(mut slot) = shared_thread.result.lock() {
                *slot = Some(result);
            }
        });
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(80))
                    .await;
                let finished = shared.result.lock().ok().and_then(|mut g| g.take());
                let cur = shared.current.load(Ordering::SeqCst);
                let total = shared.total.load(Ordering::SeqCst);
                let msg = shared.message.lock().map(|m| m.clone()).unwrap_or_default();
                let keep_running = this
                    .update(cx, |this, cx| {
                        this.extract.progress_current = cur;
                        this.extract.progress_total = total;
                        if !msg.is_empty() {
                            this.extract.progress_detail = msg.clone();
                        }
                        if let Some(result) = finished {
                        this.extract.running = false;
                        this.extract.stop_flag = None;
                        let elapsed = this
                            .extract
                            .run_started
                            .take()
                            .map(|t| t.elapsed().as_secs_f32())
                            .unwrap_or(0.0);
                        let rate = if elapsed > 0.05 { cur as f32 / elapsed } else { 0.0 };
                        match result {
                            Ok(r) => {
                                let text = format!(
                                    "提取{}：成功 {} · 跳过 {} · 失败 {} · 清理空目录 {} · 耗时 {:.1}s · 平均 {:.1} 项/s",
                                    if r.stopped { "已停止" } else { "完成" },
                                    r.succeeded,
                                    r.skipped,
                                    r.failed,
                                    r.cleaned_dirs,
                                    elapsed,
                                    rate
                                    );
                                    this.extract.items = r.items.clone();
                                    this.extract.prune_collapsed_groups();
                                    this.extract.stats_done = r.succeeded;
                                    this.extract.stats_skipped = r.skipped;
                                    this.extract.stats_error = r.failed;
                                    this.extract.stats_pending = 0;
                                    this.extract.progress_current = total;
                                    this.extract.progress_label = text.clone();
                                    this.extract.status_text = text.clone();
                                    this.extract.status_color =
                                        if r.failed > 0 || r.stopped { WARN } else { OK };
                                    this.status = format!(
                                        "{text}（撤销日志：{}）",
                                        r.log_path.unwrap_or_default().display()
                                    )
                                    .into();
                                }
                                Err(err) => {
                                let text = format!("提取失败：{err}（耗时 {elapsed:.1}s · 平均 {rate:.1} 项/s）");
                                    this.extract.progress_label = text.clone();
                                    this.extract.status_text = text.clone();
                                    this.extract.status_color = ERR;
                                    this.status = text.into();
                                }
                            }
                            cx.notify();
                            false
                        } else {
                        if !msg.is_empty() {
                            let elapsed = this
                                .extract
                                .run_started
                                .map(|t| t.elapsed().as_secs_f32())
                                .unwrap_or(0.0);
                            let pct = if total > 0 { cur * 100 / total } else { 0 };
                            let rate = if elapsed > 0.05 { cur as f32 / elapsed } else { 0.0 };
                            this.extract.progress_label =
                                format!("{cur} / {total} · {pct}% · {elapsed:.1}s · {rate:.1} 项/s · {msg}");
                            }
                            cx.notify();
                            true
                        }
                    })
                    .unwrap_or(false);
                if !keep_running {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
        Ok(())
    }

    /// 同步执行（测试/旧调用备用）：严格复用已生成的 plan；危险覆盖策略必须由调用方确认。
    #[allow(
        dead_code,
        reason = "后台 start_real 已供 UI 使用；保留同步实现用于对照与测试"
    )]
    pub fn apply_real(
        &mut self,
        overwrite_confirmed: bool,
        cx: &mut Context<FileCatApp>,
    ) -> Result<String, String> {
        let (Some(mut opts), Some(plan)) = (self.options.clone(), self.plan.clone()) else {
            return Err("还没有生成计划，无法执行".into());
        };
        if opts.conflict.is_dangerous() && !overwrite_confirmed {
            return Err("覆盖策略会替换同名文件，需要先确认".into());
        }
        opts.overwrite_confirmed = overwrite_confirmed;
        let stop = StopFlag::new();
        match execute::execute(&opts, &plan, false, &stop, &NoProgress) {
            Ok(result) => {
                let msg = format!(
                    "提取完成：成功 {} · 跳过 {} · 失败 {} · 清理空目录 {}",
                    result.succeeded, result.skipped, result.failed, result.cleaned_dirs
                );
                self.items = result.items.clone();
                self.prune_collapsed_groups();
                self.stats_done = result.succeeded;
                self.stats_skipped = result.skipped;
                self.stats_error = result.failed;
                self.stats_pending = 0;
                self.progress_label = msg.clone();
                self.status_text = msg.clone();
                self.status_color = if result.failed > 0 { ERR } else { OK };
                // 计划已被消费：引擎拒绝拿同一份计划重跑，界面同步清空待重新扫描。
                self.plan = None;
                self.options = None;
                cx.notify();
                Ok(msg)
            }
            Err(err) => {
                let msg = format!("提取失败：{err}");
                self.status_text = msg.clone();
                self.status_color = ERR;
                cx.notify();
                Err(msg)
            }
        }
    }

    /// 撤销最新一份有效提取记录（core rollback::undo_latest），成功后清空旧清单待重扫。
    #[allow(
        dead_code,
        reason = "实际 UI 走后台 confirm_extract_undo；保留同步入口供对照测试"
    )]
    pub fn undo_latest_native(&mut self, cx: &mut Context<FileCatApp>) -> Result<String, String> {
        match rollback::undo_latest(&crate::backend::data_root_string(), &NoProgress) {
            Ok(r) => {
                let mut msg = format!(
                    "文件提取撤销完成：成功 {} · 跳过 {} · 失败 {} · 恢复目录 {}",
                    r.succeeded, r.skipped, r.failed, r.restored_dirs
                );
                if !r.complete {
                    msg.push_str("（日志与备份已保留，可再次撤销）");
                }
                self.plan = None;
                self.options = None;
                self.items.clear();
                self.collapsed_groups.clear();
                self.stats_total = 0;
                self.stats_pending = 0;
                self.stats_done = 0;
                self.stats_skipped = 0;
                self.stats_conflict = 0;
                self.stats_error = 0;
                self.progress_label = msg.clone();
                self.status_text = msg.clone();
                self.status_color = if r.complete { OK } else { WARN };
                cx.notify();
                Ok(msg)
            }
            Err(err) => {
                let msg = format!("撤销失败：{err}");
                self.status_text = msg.clone();
                self.status_color = ERR;
                cx.notify();
                Err(msg)
            }
        }
    }

    fn seg(&self, cx: &mut Context<FileCatApp>, index: usize) -> AnyElement {
        let selected = self.kind_idx == index;
        div()
            .id(SharedString::from(format!("ex-kind-{index}")))
            .h(px(24.0))
            .flex()
            .flex_none()
            .items_center()
            .px(px(11.0))
            .rounded(px(R_XS))
            .bg(rgb(if selected { WHITE } else { S2 }))
            .border(px(1.0))
            .border_color(rgb(if selected { BRAND_OFF } else { S2 }))
            .cursor_pointer()
            .on_click(cx.listener(
                move |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                    this.extract.kind_idx = index;
                    this.extract
                        .invalidate_plan("提取类型已更改，请重新扫描预览");
                    cx.notify();
                },
            ))
            .child(text(
                KINDS[index].1,
                12.0,
                if selected { BRAND } else { T2 },
                false,
            ))
            .into_any_element()
    }

    fn labeled(label: &'static str, control: impl IntoElement) -> AnyElement {
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .child(text(label, 12.0, T2, false))
            .child(control)
            .into_any_element()
    }

    fn list_card(&self, cx: &mut Context<FileCatApp>) -> AnyElement {
        let filter = self.filter_input.clone();
        let query = self.filter_input.read(cx).text().trim().to_lowercase();
        let groups = grouped_visible_items(&self.items, &query);
        let visible_groups: Vec<String> = groups.iter().map(|(g, _)| g.clone()).collect();
        let can_collapse = can_collapse_all(&self.collapsed_groups, &visible_groups);
        let can_expand = can_expand_all(&self.collapsed_groups, &visible_groups);
        let head = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(14.0))
            .py(px(10.0))
            .child(text("提取清单", 16.0, T1, false))
            .child(div().w(px(8.0)))
            .child(filter)
            .child(div().w(px(8.0)))
            .child(
                button(
                    "ex-collapse",
                    "全部折叠",
                    ButtonKind::SmSoft,
                    Some("shrink"),
                    !can_collapse,
                )
                .on_click(cx.listener(
                    |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                        let query = this
                            .extract
                            .filter_input
                            .read(cx)
                            .text()
                            .trim()
                            .to_lowercase();
                        let groups = visible_group_names(&this.extract.items, &query);
                        if !can_collapse_all(&this.extract.collapsed_groups, &groups) {
                            return;
                        }
                        for group in groups {
                            this.extract.collapsed_groups.insert(group);
                        }
                        cx.notify();
                    },
                )),
            )
            .child(
                button(
                    "ex-expand",
                    "全部展开",
                    ButtonKind::SmSoft,
                    Some("expand"),
                    !can_expand,
                )
                .on_click(cx.listener(
                    |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                        let query = this
                            .extract
                            .filter_input
                            .read(cx)
                            .text()
                            .trim()
                            .to_lowercase();
                        let groups = visible_group_names(&this.extract.items, &query);
                        if !can_expand_all(&this.extract.collapsed_groups, &groups) {
                            return;
                        }
                        for group in &groups {
                            this.extract.collapsed_groups.remove(group);
                        }
                        cx.notify();
                    },
                )),
            )
            .child(div().w(px(8.0)))
            .child(
                button(
                    "ex-csv",
                    "导出 CSV",
                    ButtonKind::Sm,
                    Some("save"),
                    self.items.is_empty(),
                )
                .on_click(cx.listener(
                    |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                        if this.extract.items.is_empty() {
                            return;
                        }
                        let picked = rfd::FileDialog::new()
                            .set_directory(if this.extract.root.trim().is_empty() {
                                std::env::temp_dir()
                            } else {
                                std::path::PathBuf::from(&this.extract.root)
                            })
                            .set_file_name("FileCat-提取清单.csv")
                            .save_file();
                        if let Some(path) = picked {
                            let shown = path.to_string_lossy().into_owned();
                            this.status = match namecat_extract_core::csv::export_to_path(
                                &this.extract.items,
                                &path,
                            ) {
                                Ok(()) => format!("已导出提取 CSV：{shown}").into(),
                                Err(err) => format!("导出提取 CSV 失败：{err}").into(),
                            };
                            cx.notify();
                        }
                    },
                )),
            );

        let body: AnyElement = if self.items.is_empty() {
            empty_state(
                "inbox",
                "还没有扫描结果",
                "选好目标文件夹，点「扫描预览」生成任务清单；清单会按目标文件夹分组，可筛选、折叠或展开。",
            )
            .into_any_element()
        } else {
            self.table(&query, &groups, cx)
        };

        div()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .bg(rgb(WHITE))
            .border(px(1.0))
            .border_color(rgb(LINE))
            .rounded(px(R_CARD))
            .overflow_hidden()
            .child(head)
            .child(hline(LINE))
            .child(body)
            .into_any_element()
    }

    fn table(
        &self,
        query: &str,
        groups: &[(String, Vec<(usize, &PlanItem)>)],
        cx: &mut Context<FileCatApp>,
    ) -> AnyElement {
        let widths = [200.0_f32, 200.0, 260.0, 260.0, 84.0, 92.0];
        let headers = [
            "文件名",
            "来源目录",
            "原位置",
            "目标位置",
            "大小",
            "状态",
            "说明",
        ];
        let mut header = div()
            .h(px(30.0))
            .flex_none()
            .flex()
            .items_center()
            .bg(rgb(S1))
            .border_b(px(1.0))
            .border_color(rgb(LINE));
        for (i, title) in headers.iter().enumerate() {
            let mut cell = div()
                .h_full()
                .flex()
                .items_center()
                .px(px(10.0))
                .flex_none();
            if let Some(w) = widths.get(i) {
                cell = cell.w(px(*w));
            } else {
                cell = cell.flex_1().min_w(px(0.0));
            }
            cell = cell
                .border_r(px(1.0))
                .border_color(rgb(LINE))
                .child(text(*title, 12.0, T2, false));
            header = header.child(cell);
        }
        let entries = build_extract_entries(groups, &self.collapsed_groups);

        // 只有行的类型序列变化（筛选/折叠/重新扫描）才重建高度缓存，不能因为
        // 普通状态重绘把用户滚动位置重置回顶部。
        use std::hash::{Hash, Hasher};
        let mut hasher = std::hash::DefaultHasher::new();
        query.hash(&mut hasher);
        for entry in &entries {
            match entry {
                ExtractListEntry::Group { .. } => 0u8,
                ExtractListEntry::Row { .. } => 1u8,
            }
            .hash(&mut hasher);
        }
        let cache_key = hasher.finish();
        if self.rows_cache_key.get() != cache_key {
            self.rows_scroll
                .reset_with_uniform_height(entries.len(), px(30.0));
            self.rows_cache_key.set(cache_key);
        }
        let entity = cx.entity();
        let rows = list(
            self.rows_scroll.clone(),
            move |entry_index, _window, _cx| match &entries[entry_index] {
                ExtractListEntry::Group {
                    group,
                    count,
                    collapsed,
                } => {
                    let group_for_click = group.clone();
                    let toggle = entity.clone();
                    div()
                        .id(SharedString::from(format!("ex-group-{group}")))
                        .h(px(28.0))
                        .w_full()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .px(px(10.0))
                        .bg(rgb(0xF5F5F5))
                        .border_b(px(1.0))
                        .border_color(rgb(LINE))
                        .cursor_pointer()
                        .on_click(move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                            let pivot = group_for_click.clone();
                            toggle.update(cx, |this, cx| {
                                if !this.extract.collapsed_groups.remove(&pivot) {
                                    this.extract.collapsed_groups.insert(pivot);
                                }
                                cx.notify();
                            });
                        })
                        .child(icon(if *collapsed { "right" } else { "down" }, T2, 12.0))
                        .child(icon("folder", T2, 13.0))
                        .child(text(group.clone(), 12.0, T1, false))
                        .child(text(format!("{count} 项"), 12.0, T3, false))
                        .into_any_element()
                }
                ExtractListEntry::Row {
                    index,
                    values,
                    color,
                } => {
                    let mut row = div()
                        .id(SharedString::from(format!("ex-row-{index}")))
                        .h(px(30.0))
                        .w_full()
                        .flex()
                        .items_center()
                        .border_b(px(1.0))
                        .border_color(rgb(0xF0F0F0))
                        .hover(|s| s.bg(rgb(S1)));
                    for (ci, val) in values.iter().enumerate() {
                        let mut cell = div()
                            .h_full()
                            .flex()
                            .items_center()
                            .px(px(10.0))
                            .flex_none()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .font_family(FONT)
                            .text_size(px(12.0))
                            .text_color(rgb(if ci == 5 {
                                *color
                            } else if ci == 6 {
                                T3
                            } else {
                                T1
                            }));
                        if let Some(w) = widths.get(ci) {
                            cell = cell.w(px(*w));
                        } else {
                            cell = cell.flex_1().min_w(px(0.0));
                        }
                        row = row.child(cell.child(val.clone()));
                    }
                    row.into_any_element()
                }
            },
        )
        .flex_1()
        .min_h(px(0.0))
        .w_full();
        div()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.0))
                    .flex()
                    .flex_col()
                    .child(rows)
                    .child(crate::scrollbar::vertical_virtual(&self.rows_scroll)),
            )
            .into_any_element()
    }

    pub fn render(&self, cx: &mut Context<FileCatApp>) -> AnyElement {
        let has_root = !self.root.trim().is_empty();
        let running = self.running;
        let has_plan = self.plan.is_some() && !running;
        let actions = [
            button(
                "ex-open",
                "打开目录",
                ButtonKind::Normal,
                Some("open"),
                !has_root,
            )
            .on_click(cx.listener(
                |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, _cx| {
                    let root = this.extract.root.trim().to_string();
                    if !root.is_empty() {
                        let _ = std::process::Command::new("explorer").arg(&root).spawn();
                        this.status = format!("已打开目录：{root}").into();
                    }
                },
            ))
            .into_any_element(),
            button(
                "ex-logs",
                "撤销日志",
                ButtonKind::Normal,
                Some("history"),
                false,
            )
            .on_click(cx.listener(
                |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, _cx| {
                    let dir = crate::backend::data_root()
                        .join("Extract")
                        .join("Rollback_Log");
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = std::process::Command::new("explorer").arg(&dir).spawn();
                    this.status = "已打开提取撤销日志目录".into();
                },
            ))
            .into_any_element(),
            button(
                "ex-undo",
                "撤销上次",
                ButtonKind::Normal,
                Some("refresh"),
                false,
            )
            .on_click(cx.listener(
                |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                    this.pending_extract_undo = true;
                    cx.notify();
                },
            ))
            .into_any_element(),
        ];
        let head = page_head(
            "文件提取",
            "递归扫描子目录，把文件集中到目标文件夹；先预览、再模拟或执行，全程可撤销",
            actions,
        );

        let path_text: gpui::SharedString = if has_root {
            self.root.clone().into()
        } else {
            "选择或手动输入目标文件夹路径…".into()
        };
        let row1 = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(input_shell(
                None,
                36.0,
                Some("folder"),
                path_text,
                !has_root,
            ))
            .child(
                button(
                    "ex-browse",
                    "浏览…",
                    ButtonKind::Normal,
                    Some("folder"),
                    false,
                )
                .on_click(cx.listener(
                    |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                            this.extract.root = dir.to_string_lossy().into_owned();
                            this.extract.plan = None;
                            this.extract.items.clear();
                            this.extract.collapsed_groups.clear();
                            this.extract.status_text = "已选择目录，等待扫描".into();
                            cx.notify();
                        }
                    },
                )),
            )
            .child(
                button("ex-scan", "扫描预览", ButtonKind::Cta, Some("scan"), false).on_click(
                    cx.listener(
                        |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                            this.extract.scan(cx);
                        },
                    ),
                ),
            );
        let seg = div()
            .h(px(28.0))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.0))
            .px(px(3.0))
            .rounded(px(R_CARD))
            .border(px(1.0))
            .border_color(rgb(LINE))
            .bg(rgb(S2))
            .child(self.seg(cx, 0))
            .child(self.seg(cx, 1))
            .child(self.seg(cx, 2));
        let row2 = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(Self::labeled("提取类型", seg))
            .child(div().flex_1())
            .child(text(
                format!(
                    "已扫描 {} 项",
                    self.items.len().max(if has_plan { 0 } else { 0 })
                ),
                11.0,
                T3,
                false,
            ));
        let toolbar = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .p(px(14.0))
            .pb(px(12.0))
            .bg(rgb(WHITE))
            .border(px(1.0))
            .border_color(rgb(LINE))
            .rounded(px(R_CARD))
            .child(row1)
            .child(row2);

        let mode_probe = crate::dropdown::probe("ex-mode");
        let mode = div()
            .relative()
            .flex_none()
            .child(
                select_box("ex-mode", MODES[self.mode_idx].1, 128.0, 32.0).on_click(cx.listener(
                    |this: &mut FileCatApp, event: &gpui::ClickEvent, _window: &mut Window, cx| {
                        let items = MODES
                            .iter()
                            .enumerate()
                            .map(|(i, (_, label))| DropdownItem::new(i.to_string(), *label))
                            .collect();
                        let p = event.position();
                        let selected = this.extract.mode_idx.to_string();
                        this.dropdown.open_at(
                            "ex-mode",
                            128.0,
                            items,
                            Some(selected),
                            gpui::point(p.x - px(64.0), p.y + px(8.0)),
                        );
                        cx.notify();
                    },
                )),
            )
            .child(mode_probe);
        let depth_probe = crate::dropdown::probe("ex-depth");
        let depth = div()
            .relative()
            .flex_none()
            .child(
                select_box("ex-depth", DEPTHS[self.depth_idx].1, 112.0, 32.0).on_click(
                    cx.listener(
                        |this: &mut FileCatApp,
                         event: &gpui::ClickEvent,
                         _window: &mut Window,
                         cx| {
                            let items = DEPTHS
                                .iter()
                                .enumerate()
                                .map(|(i, (_, label))| DropdownItem::new(i.to_string(), *label))
                                .collect();
                            let p = event.position();
                            let selected = this.extract.depth_idx.to_string();
                            this.dropdown.open_at(
                                "ex-depth",
                                112.0,
                                items,
                                Some(selected),
                                gpui::point(p.x - px(56.0), p.y + px(8.0)),
                            );
                            cx.notify();
                        },
                    ),
                ),
            )
            .child(depth_probe);
        let conflict_probe = crate::dropdown::probe("ex-conflict");
        let conflict = div()
            .relative()
            .flex_none()
            .child(
                select_box("ex-conflict", POLICIES[self.conflict_idx].1, 140.0, 32.0).on_click(
                    cx.listener(
                        |this: &mut FileCatApp,
                         event: &gpui::ClickEvent,
                         _window: &mut Window,
                         cx| {
                            let items = POLICIES
                                .iter()
                                .enumerate()
                                .map(|(i, (_, label))| DropdownItem::new(i.to_string(), *label))
                                .collect();
                            let p = event.position();
                            let selected = this.extract.conflict_idx.to_string();
                            this.dropdown.open_at(
                                "ex-conflict",
                                140.0,
                                items,
                                Some(selected),
                                gpui::point(p.x - px(70.0), p.y + px(8.0)),
                            );
                            cx.notify();
                        },
                    ),
                ),
            )
            .child(conflict_probe);
        let clean = div()
            .id("ex-clean")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .cursor_pointer()
            .on_click(cx.listener(
                |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                    this.extract.clean_empty_dirs = !this.extract.clean_empty_dirs;
                    this.extract.invalidate_plan("选项已改动，请重新扫描预览");
                    cx.notify();
                },
            ))
            .child(checkbox(self.clean_empty_dirs))
            .child(text("清理空文件夹", 12.0, T1, false));
        let opt_row1 = div()
            .flex()
            .items_center()
            .gap(px(14.0))
            .child(Self::labeled("搬运方式", mode))
            .child(Self::labeled("扫描深度", depth))
            .child(Self::labeled("同名处理", conflict))
            .child(clean)
            .child(div().flex_1());
        let dirs = self.exclude_dirs_input.clone();
        let exts = self.exclude_exts_input.clone();
        let opt_row2 = div()
            .flex()
            .items_center()
            .gap(px(14.0))
            .child(Self::labeled("排除目录", dirs))
            .child(Self::labeled("排除扩展名", exts))
            .child(div().flex_1());
        let options = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .p(px(14.0))
            .py(px(12.0))
            .bg(rgb(WHITE))
            .border(px(1.0))
            .border_color(rgb(LINE))
            .rounded(px(R_CARD))
            .child(opt_row1)
            .child(opt_row2);

        let pct = if self.progress_total > 0 {
            (self.progress_current as f32 / self.progress_total as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        // 执行期间列表行要等后台线程完成后才有最终状态；顶部横幅、实时计数、
        // 进度条与按钮文案必须立即反映「已开始、处理到哪、如何停止」，不能让
        // 用户面对仍显示旧“待处理/可执行”的静止清单误以为没有反应。
        let (processed, shown_pending) = live_footer_counts(
            running,
            self.stats_total,
            self.progress_current,
            self.stats_done,
            self.stats_pending,
        );
        let shown_done_label = if running { "已处理" } else { "完成" };
        let apply_label = if running {
            format!("正在提取… {}%", (pct * 100.0).round() as u32)
        } else {
            "开始提取".to_string()
        };
        let apply_icon = if running { "refresh" } else { "check" };
        let running_banner = if running {
            div()
                .h(px(44.0))
                .flex_none()
                .flex()
                .items_center()
                .gap(px(10.0))
                .px(px(14.0))
                .rounded(px(R_CARD))
                .bg(rgb(BRAND_SOFT))
                .border(px(1.0))
                .border_color(rgb(BRAND))
                .child(icon("refresh", BRAND, 18.0))
                .child(text(
                    format!("正在提取：{}", self.progress_label),
                    16.0,
                    T1,
                    true,
                ))
                .child(div().flex_1())
                .child(text(
                    "后台执行中，可点击「停止」；当前文件完成后停下",
                    12.0,
                    T2,
                    false,
                ))
                .into_any_element()
        } else {
            div().into_any_element()
        };
        let progress_row = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .flex_1()
                    .h(px(6.0))
                    .rounded(px(3.0))
                    .bg(rgb(S2))
                    .child(div().h_full().w(relative(pct)).rounded(px(3.0)).bg(rgb(
                        if self.running {
                            BRAND
                        } else if self.progress_total > 0 {
                            OK
                        } else {
                            S2
                        },
                    ))),
            )
            .child(text(self.progress_label.clone(), 12.0, T2, false));
        let footer_row = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(chip("共", self.stats_total, Tone::Info))
            .child(chip("待处理", shown_pending, Tone::Info))
            .child(chip(shown_done_label, processed, Tone::Ok))
            .child(chip("跳过", self.stats_skipped, Tone::Muted))
            .child(chip("冲突", self.stats_conflict, Tone::Warn))
            .child(chip("失败", self.stats_error, Tone::Err))
            .child(div().flex_1())
            .child(
                button(
                    "ex-dry",
                    "模拟运行",
                    ButtonKind::Mid,
                    Some("play"),
                    !has_plan || running,
                )
                .on_click(cx.listener(
                    |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                        this.extract.dry_run(cx);
                    },
                )),
            )
            .child(
                button("ex-stop", "停止", ButtonKind::Mid, Some("x"), !running).on_click(
                    cx.listener(
                        |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                            if let Some(stop) = this.extract.stop_flag.as_ref() {
                                stop.stop();
                                this.extract.progress_label = format!(
                                    "{} / {} · 正在停止（当前文件完成后停下）…",
                                    this.extract.progress_current, this.extract.progress_total
                                );
                                this.extract.status_text = "正在停止提取…".into();
                                this.status = "正在停止提取…".into();
                                cx.notify();
                            }
                        },
                    ),
                ),
            )
            .child(
                button(
                    "ex-apply",
                    apply_label,
                    ButtonKind::Cta,
                    Some(apply_icon),
                    !has_plan || running,
                )
                .on_click(cx.listener(
                    |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                        if this.extract.plan.is_some() {
                            if this.extract.conflict_idx == 2 {
                                this.pending_extract_apply = true;
                            } else {
                                match this.extract.start_real(false, cx) {
                                    Ok(()) => this.status = "正在后台执行提取…".into(),
                                    Err(msg) => this.status = msg.into(),
                                }
                            }
                            cx.notify();
                        }
                    },
                )),
            );
        let footer = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .px(px(14.0))
            .py(px(10.0))
            .bg(rgb(WHITE))
            .border(px(1.0))
            .border_color(rgb(LINE))
            .rounded(px(R_CARD))
            .child(progress_row)
            .child(footer_row);

        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(GAP))
            .px(px(MARGIN_X))
            .pt(px(MARGIN_T))
            .pb(px(MARGIN_B))
            .on_drop(cx.listener(
                |this: &mut FileCatApp, paths: &ExternalPaths, _window: &mut Window, cx| {
                    let Some(first) = paths.paths().first() else {
                        return;
                    };
                    if this.extract.running {
                        this.status = "提取任务正在运行，暂不能更换目录".into();
                        cx.notify();
                        return;
                    }
                    let dir = if first.is_dir() {
                        first.clone()
                    } else {
                        first
                            .parent()
                            .map(|p| p.to_path_buf())
                            .unwrap_or_else(|| first.clone())
                    };
                    let root = dir.to_string_lossy().into_owned();
                    this.extract.root = root.clone();
                    this.extract.plan = None;
                    this.extract.options = None;
                    this.extract.items.clear();
                    this.extract.collapsed_groups.clear();
                    this.extract.stats_total = 0;
                    this.extract.stats_pending = 0;
                    this.extract.stats_done = 0;
                    this.extract.stats_skipped = 0;
                    this.extract.stats_conflict = 0;
                    this.extract.stats_error = 0;
                    this.extract.status_text = "已拖入目录，点击「扫描预览」生成清单".into();
                    this.extract.progress_label = "就绪".into();
                    this.status = format!("已拖入目录：{root}").into();
                    cx.notify();
                },
            ))
            .child(head)
            .child(toolbar)
            .child(options)
            .child(running_banner)
            .child(self.list_card(cx))
            .child(footer)
            .into_any_element()
    }
}

/// 提取执行期间用轮询到的已处理数实时驱动底部计数；完成后保留引擎给出的
/// 精确成功/跳过分类，避免运行中仍显示旧的“待处理 N、完成 0”。
fn live_footer_counts(
    running: bool,
    total: usize,
    current: usize,
    done: usize,
    pending: usize,
) -> (usize, usize) {
    if running {
        let processed = current.min(total);
        (processed, total.saturating_sub(processed))
    } else {
        (done, pending)
    }
}

pub fn human_size(n: u64) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const KB: f64 = 1024.0;
    let v = n as f64;
    if v >= GB {
        format!("{:.1} GB", v / GB)
    } else if v >= MB {
        format!("{:.1} MB", v / MB)
    } else if v >= KB {
        format!("{:.1} KB", v / KB)
    } else {
        format!("{n} B")
    }
}

pub fn status_color(status: FileStatus) -> u32 {
    match status {
        FileStatus::Pending | FileStatus::Ready => T2,
        FileStatus::Renamed | FileStatus::DryRun => INFO,
        FileStatus::Conflict => WARN,
        FileStatus::Skip | FileStatus::Stopped => T3,
        FileStatus::Error => ERR,
        FileStatus::Done => OK,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn defaults_match_python_extract_form_state() {
        let opts = ExtractOptions {
            mode: ExtractMode::from_str(MODES[0].0),
            conflict: ConflictPolicy::from_str(POLICIES[0].0),
            kind: ExtractKind::from_str(KINDS[0].0),
            max_depth: DEPTHS[0].0.parse().unwrap_or(0),
            clean_empty_dirs: true,
            ..ExtractOptions::default()
        };
        assert_eq!(opts.mode, ExtractMode::Flatten);
        assert_eq!(opts.conflict, ConflictPolicy::Rename);
        assert_eq!(opts.kind, ExtractKind::All);
        assert_eq!(opts.max_depth, 0);
        assert!(opts.clean_empty_dirs);
        assert!(!opts.overwrite_confirmed);
    }

    #[test]
    fn native_scan_and_dry_run_never_touch_files() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let base =
            std::env::temp_dir().join(format!("filecat_gpui_{}_{}", std::process::id(), stamp));
        let root = base.join("root");
        fs::create_dir_all(root.join("sub")).expect("create temp tree");
        let files = [
            root.join("a.jpg"),
            root.join("sub").join("b.mp4"),
            root.join("sub").join("c.txt"),
        ];
        for file in &files {
            fs::write(file, b"x").expect("write temp fixture");
        }
        let opts = ExtractOptions {
            root: root.to_string_lossy().into_owned(),
            program_root: base.join("program").to_string_lossy().into_owned(),
            mode: ExtractMode::Flatten,
            conflict: ConflictPolicy::Rename,
            kind: ExtractKind::All,
            max_depth: 0,
            exclude_dirs: Vec::new(),
            exclude_exts: Vec::new(),
            clean_empty_dirs: true,
            overwrite_confirmed: false,
        };
        let plan = plan::build_plan(&opts).expect("native plan");
        assert_eq!(
            plan.items.len(),
            3,
            "three files should be scheduled for flattening"
        );
        let stats = plan.stats();
        assert_eq!(stats.total, 3);
        let stop = StopFlag::new();
        let result = execute::execute(&opts, &plan, true, &stop, &NoProgress).expect("dry run");
        assert!(result.dry_run);
        assert!(
            files.iter().all(|f| f.exists()),
            "dry run must not move any file"
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn native_real_execute_writes_log_and_undo_path_restores() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let base = std::env::temp_dir().join(format!(
            "filecat_gpui_exreal_{}_{}",
            std::process::id(),
            stamp
        ));
        let root = base.join("root");
        fs::create_dir_all(root.join("sub1")).expect("create sub1");
        fs::create_dir_all(root.join("sub2")).expect("create sub2");
        fs::write(root.join("sub1").join("a.jpg"), b"aaa").expect("write a");
        fs::write(root.join("sub2").join("b.jpg"), b"bbb").expect("write b");
        let opts = ExtractOptions {
            root: root.to_string_lossy().into_owned(),
            program_root: base.join("program").to_string_lossy().into_owned(),
            mode: ExtractMode::Flatten,
            conflict: ConflictPolicy::Rename,
            kind: ExtractKind::All,
            max_depth: 0,
            exclude_dirs: Vec::new(),
            exclude_exts: Vec::new(),
            clean_empty_dirs: true,
            overwrite_confirmed: false,
        };
        let plan = plan::build_plan(&opts).expect("plan");
        let stop = StopFlag::new();
        let result =
            execute::execute(&opts, &plan, false, &stop, &NoProgress).expect("real execute");
        assert_eq!(result.succeeded, 2, "errors: {:?}", result.errors);
        assert!(
            root.join("a.jpg").is_file() && root.join("b.jpg").is_file(),
            "files moved to root"
        );
        let log = result
            .log_path
            .expect("real execution must write rollback log");
        assert!(log.is_file(), "log exists: {log:?}");
        let undone = rollback::undo_path(&log, &NoProgress).expect("native undo");
        assert!(undone.complete, "undo complete: {:?}", undone.errors);
        assert!(root.join("sub1").join("a.jpg").is_file());
        assert!(root.join("sub2").join("b.jpg").is_file());
        assert!(!root.join("a.jpg").exists() && !root.join("b.jpg").exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn running_footer_counts_follow_live_progress_and_clamp_at_total() {
        assert_eq!(live_footer_counts(true, 900, 0, 0, 900), (0, 900));
        assert_eq!(live_footer_counts(true, 900, 51, 0, 900), (51, 849));
        assert_eq!(live_footer_counts(true, 900, 1200, 0, 900), (900, 0));
        // 完成后切回引擎精确分类，不把运行中的“已处理”误当成仅成功数。
        assert_eq!(live_footer_counts(false, 900, 899, 897, 1), (897, 1));
        assert_eq!(live_footer_counts(false, 0, 0, 0, 0), (0, 0));
    }

    fn plan_item(name: &str, target_dir: &str) -> PlanItem {
        let dir = std::path::PathBuf::from(target_dir);
        PlanItem {
            index: 0,
            name: name.to_string(),
            source: dir.join(name),
            source_dir: dir.clone(),
            target: dir.join(name),
            target_dir: dir,
            size: 1,
            depth: 1,
            status: FileStatus::Ready,
            message: "可执行".into(),
            renamed: false,
            overwritten: false,
            backup: None,
        }
    }

    #[test]
    fn extract_list_groups_same_target_folder_once_and_toggles_all_visible_groups() {
        // 模拟「逐级上移」：同一目标目录 root 的条目中间夹着 sub2 的条目，
        // 必须只生成一个 root 组标题，不能出现 root / sub2 / root 三个分组。
        let items = vec![
            plan_item("a.txt", r"D:\root"),
            plan_item("c.mp4", r"D:\root"),
            plan_item("e.png", r"D:\root\sub2"),
            plan_item("f.txt", r"D:\root"),
        ];
        let groups = grouped_visible_items(&items, "");
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].0, r"D:\root");
        assert_eq!(groups[0].1.len(), 3);
        assert_eq!(groups[1].0, r"D:\root\sub2");
        assert_eq!(groups[1].1.len(), 1);

        let mut collapsed = HashSet::new();
        let entries = build_extract_entries(&groups, &collapsed);
        assert_eq!(entries.len(), 6, "2 个组标题 + 4 行");
        assert_eq!(
            entries[0],
            ExtractListEntry::Group {
                group: r"D:\root".into(),
                count: 3,
                collapsed: false,
            }
        );
        assert_eq!(
            entries[4],
            ExtractListEntry::Group {
                group: r"D:\root\sub2".into(),
                count: 1,
                collapsed: false,
            }
        );

        let names: Vec<String> = groups.iter().map(|(group, _)| group.clone()).collect();
        assert!(can_collapse_all(&collapsed, &names));
        assert!(!can_expand_all(&collapsed, &names));

        collapsed.extend(names.iter().cloned());
        assert!(!can_collapse_all(&collapsed, &names));
        assert!(can_expand_all(&collapsed, &names));
        let collapsed_entries = build_extract_entries(&groups, &collapsed);
        assert_eq!(collapsed_entries.len(), 2, "全部折叠后只剩两个组标题");
        assert!(collapsed_entries.iter().all(|entry| matches!(
            entry,
            ExtractListEntry::Group {
                collapsed: true,
                ..
            }
        )));

        // 筛选到单个组时，折叠/展开只作用于眼前可见的组，不误改隐藏组的状态。
        let filtered_groups = grouped_visible_items(&items, "e.png");
        assert_eq!(filtered_groups.len(), 1);
        assert_eq!(filtered_groups[0].0, r"D:\root\sub2");
        let filtered_names: Vec<String> = filtered_groups
            .iter()
            .map(|(group, _)| group.clone())
            .collect();
        let mut mixed = collapsed.clone();
        mixed.insert(r"D:\hidden".into());
        assert!(can_expand_all(&mixed, &filtered_names));
        for group in &filtered_names {
            mixed.remove(group);
        }
        assert!(mixed.contains(r"D:\root"), "隐藏组的折叠状态保持不变");
        assert!(mixed.contains(r"D:\hidden"));
        assert!(!mixed.contains(r"D:\root\sub2"));
    }

    #[test]
    fn extract_filter_counts_visible_rows_and_disables_buttons_when_nothing_matches() {
        let items = vec![
            plan_item("a.txt", r"D:\root"),
            plan_item("e.png", r"D:\root\sub2"),
            plan_item("f.txt", r"D:\root"),
        ];
        let none = visible_group_names(&items, "没有这个文件");
        assert!(none.is_empty());
        let collapsed = HashSet::new();
        assert!(!can_collapse_all(&collapsed, &none));
        assert!(!can_expand_all(&collapsed, &none));

        let filtered = grouped_visible_items(&items, "e.png");
        assert_eq!(filtered.len(), 1);
        let entries = build_extract_entries(&filtered, &collapsed);
        assert_eq!(entries.len(), 2, "1 个组标题 + 1 行命中");
        assert_eq!(
            entries[0],
            ExtractListEntry::Group {
                group: r"D:\root\sub2".into(),
                count: 1,
                collapsed: false,
            }
        );
    }
}
