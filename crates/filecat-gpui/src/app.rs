//! GPUI 根视图：顶栏 + 侧栏 + 四页堆栈 + 状态栏 + LLM 气泡 + 撤销确认弹层。

use gpui::prelude::*;
use gpui::{
    AnyElement, Context, FocusHandle, FontWeight, IntoElement, SharedString, Window, div, img, px,
    rgb, rgba,
};

use namecat_core::logs as rename_logs;
use namecat_extract_core::model::NoProgress;
use namecat_extract_core::rollback as extract_logs;

use crate::backend::history::RecordKind;
use crate::backend::prefs;
use crate::pages::extract::ExtractPage;
use crate::pages::history::HistoryPage;
use crate::pages::llm::LlmPage;
use crate::pages::workspace::{ApplySnapshot, WorkspacePage};
use crate::theme::*;
use crate::widgets::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Workspace,
    Extract,
    History,
    Llm,
}

#[cfg(test)]
mod tests {
    use super::{Page, RootShortcut, llm_refine_status, root_shortcut};

    #[test]
    fn llm_refine_status_distinguishes_success_partial_and_total_failure() {
        assert_eq!(
            llm_refine_status(5, 0),
            "LLM 精简完成：采用 5 项建议，已重新校验预览"
        );
        assert_eq!(
            llm_refine_status(2, 1),
            "LLM 精简部分完成：采用 2 项，1 批失败"
        );
        assert_eq!(llm_refine_status(0, 1), "LLM 精简失败：采用 0 项，1 批失败");
        assert!(!llm_refine_status(0, 2).contains("部分完成"));
    }

    #[test]
    fn root_shortcuts_map_pages_and_gate_page_scoped_commands() {
        assert_eq!(
            root_shortcut("1", true, Page::Llm, false),
            Some(RootShortcut::Goto(Page::Workspace))
        );
        assert_eq!(
            root_shortcut("2", true, Page::Workspace, false),
            Some(RootShortcut::Goto(Page::Extract))
        );
        assert_eq!(
            root_shortcut("3", true, Page::Workspace, false),
            Some(RootShortcut::Goto(Page::History))
        );
        assert_eq!(
            root_shortcut("4", true, Page::Workspace, false),
            Some(RootShortcut::Goto(Page::Llm))
        );
        assert_eq!(
            root_shortcut("f5", false, Page::Workspace, false),
            Some(RootShortcut::RescanWorkspace)
        );
        assert_eq!(root_shortcut("f5", false, Page::Extract, false), None);
        assert_eq!(root_shortcut("f5", true, Page::Workspace, false), None);
        assert_eq!(
            root_shortcut("enter", true, Page::Workspace, false),
            Some(RootShortcut::ConfirmWorkspaceApply)
        );
        assert_eq!(root_shortcut("enter", true, Page::Llm, false), None);
        assert_eq!(root_shortcut("enter", false, Page::Workspace, false), None);
        assert_eq!(root_shortcut("5", true, Page::Workspace, false), None);
        // 放大预览时 Esc 还原：只在工作台且处于放大状态时生效。
        assert_eq!(
            root_shortcut("escape", false, Page::Workspace, true),
            Some(RootShortcut::RestoreWorkspacePreview)
        );
        assert_eq!(root_shortcut("escape", false, Page::Workspace, false), None);
        assert_eq!(root_shortcut("escape", false, Page::Extract, true), None);
        assert_eq!(root_shortcut("escape", true, Page::Workspace, true), None);
    }
}

/// 工作台 LLM 精简完成后的状态栏结论：全部成功 / 部分成功 / 全部批次失败。
pub fn llm_refine_status(used: usize, failed_batches: usize) -> String {
    if failed_batches == 0 {
        format!("LLM 精简完成：采用 {used} 项建议，已重新校验预览")
    } else if used == 0 {
        format!("LLM 精简失败：采用 0 项，{failed_batches} 批失败")
    } else {
        format!("LLM 精简部分完成：采用 {used} 项，{failed_batches} 批失败")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootShortcut {
    Goto(Page),
    RescanWorkspace,
    ConfirmWorkspaceApply,
    RestoreWorkspacePreview,
}

/// 根视图快捷键语义（与平台按键采集解耦，便于单元测试）。
pub fn root_shortcut(
    key: &str,
    control: bool,
    active: Page,
    workspace_preview_focus: bool,
) -> Option<RootShortcut> {
    if control {
        if let Some(page) = match key {
            "1" => Some(Page::Workspace),
            "2" => Some(Page::Extract),
            "3" => Some(Page::History),
            "4" => Some(Page::Llm),
            _ => None,
        } {
            return Some(RootShortcut::Goto(page));
        }
        if key == "enter" && active == Page::Workspace {
            return Some(RootShortcut::ConfirmWorkspaceApply);
        }
    }
    if key == "escape" && !control && active == Page::Workspace && workspace_preview_focus {
        return Some(RootShortcut::RestoreWorkspacePreview);
    }
    if key == "f5" && !control && active == Page::Workspace {
        return Some(RootShortcut::RescanWorkspace);
    }
    None
}

impl Page {
    fn index(self) -> usize {
        match self {
            Self::Workspace => 0,
            Self::Extract => 1,
            Self::History => 2,
            Self::Llm => 3,
        }
    }
}

pub struct PendingUndo {
    pub index: usize,
    pub title: String,
    pub message: String,
    pub is_extract: bool,
}

#[derive(Clone, Debug)]
pub struct PendingApply {
    pub count: usize,
    pub skipped: usize,
    pub snapshot: ApplySnapshot,
}

pub struct FileCatApp {
    pub active: Page,
    pub workspace: WorkspacePage,
    pub extract: ExtractPage,
    pub history: HistoryPage,
    pub llm: LlmPage,
    pub status: SharedString,
    pub status_path: SharedString,
    pub pending_undo: Option<PendingUndo>,
    pub pending_apply: Option<PendingApply>,
    pub pending_extract_apply: bool,
    pub pending_extract_undo: bool,
    pub undo_running: bool,
    pub history_generation: u64,
    pub help_open: bool,
    pub focus_handle: FocusHandle,
    pub initial_focus_done: bool,
    pub dropdown: crate::dropdown::DropdownState,
}

impl FileCatApp {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let root = std::env::var("FILECAT_GPUI_START_ROOT")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(prefs::last_root);
        // 仅用于截图回归/无头验证：可指定启动页，正常运行默认进入文件重命名。
        let active = match std::env::var("FILECAT_GPUI_START_PAGE")
            .unwrap_or_default()
            .as_str()
        {
            "extract" => Page::Extract,
            "history" => Page::History,
            "llm" => Page::Llm,
            _ => Page::Workspace,
        };
        let mut extract = ExtractPage::new(cx);
        extract.root = std::env::var("FILECAT_GPUI_START_ROOT").unwrap_or_default();
        let llm = LlmPage::new(cx);
        let mut app = Self {
            active,
            workspace: WorkspacePage::new(cx, root.clone()),
            extract,
            history: HistoryPage::new(),
            llm,
            status: "就绪".into(),
            status_path: if root.is_empty() {
                "".into()
            } else {
                root.into()
            },
            pending_undo: None,
            pending_apply: None,
            pending_extract_apply: false,
            pending_extract_undo: false,
            undo_running: false,
            history_generation: 0,
            help_open: false,
            focus_handle: cx.focus_handle(),
            initial_focus_done: false,
            dropdown: crate::dropdown::DropdownState::new(),
        };
        match active {
            Page::History => {
                app.history.reload();
                app.status = app.history.message.clone().into();
            }
            Page::Llm => {
                app.llm.reload(cx);
            }
            _ => {}
        }
        if active == Page::Extract {
            app.extract.scan(cx);
        }
        if active == Page::Workspace
            && std::env::var("FILECAT_GPUI_AUTOSCAN").is_ok_and(|v| v == "1")
        {
            app.workspace.root = app.workspace.path_input.read(cx).text().trim().to_string();
            app.status_path = app.workspace.root.clone().into();
            app.workspace.scan(cx);
        }
        if active == Page::Workspace
            && std::env::var("FILECAT_GPUI_DEMO_RULE").is_ok_and(|v| v == "1")
        {
            let rule = crate::pages::workspace::default_rule("replace");
            let mut rule = rule;
            rule.a = "a".into();
            rule.b = "A".into();
            app.workspace
                .rule_a_input
                .update(cx, |input, cx| input.set_text("a", cx));
            app.workspace
                .rule_b_input
                .update(cx, |input, cx| input.set_text("A", cx));
            app.workspace.rules.push(rule);
            app.workspace.selected_rule = Some(0);
            app.workspace.recompute(cx);
            app.status = "预览已更新：5 项".into();
        }
        cx.observe(&app.workspace.path_input, |this: &mut FileCatApp, _, cx| {
            let root = this.workspace.path_input.read(cx).text().trim().to_string();
            if root != this.workspace.root {
                this.workspace.root = root.clone();
                this.workspace.scan_result = None;
                this.workspace.scanned = 0;
            }
            this.status_path = root.into();
            cx.notify();
        })
        .detach();
        for input in [
            &app.workspace.rule_a_input,
            &app.workspace.rule_b_input,
            &app.workspace.rule_c_input,
            &app.workspace.rule_step_input,
            &app.workspace.rule_scope_input,
            &app.workspace.rule_reverse_input,
            &app.workspace.rule_selector_input,
            &app.workspace.rule_charset_input,
            &app.workspace.rule_occurrence_input,
            &app.workspace.rule_style_input,
        ] {
            cx.observe(input, |this: &mut FileCatApp, _, cx| {
                this.workspace.on_rule_edited(cx);
                cx.notify();
            })
            .detach();
        }
        for input in [
            &app.llm.name_input,
            &app.llm.base_url_input,
            &app.llm.models_url_input,
            &app.llm.manual_model_input,
            &app.llm.api_key_input,
        ] {
            cx.observe(input, |this: &mut FileCatApp, _, cx| {
                if this.llm.suppress_dirty_notifications > 0 {
                    this.llm.suppress_dirty_notifications -= 1;
                    return;
                }
                this.llm.mark_config_changed();
                cx.notify();
            })
            .detach();
        }
        for input in [
            &app.extract.exclude_dirs_input,
            &app.extract.exclude_exts_input,
        ] {
            cx.observe(input, |this: &mut FileCatApp, _, cx| {
                if this.extract.plan.is_some() {
                    this.extract.invalidate_plan("选项已改动，请重新扫描预览");
                    cx.notify();
                }
            })
            .detach();
        }
        app
    }

    /// 工作台存在启用的 LLM 规则时，后台批量请求建议并回填原生算名。
    /// 使用与供应商配置页相同的本机配置/DPAPI 密钥，不经过 Python。
    pub fn start_workspace_llm(&mut self, cx: &mut Context<Self>) {
        if self.workspace.llm_running || self.workspace.executing || self.workspace.scanning {
            return;
        }
        let Some(scan) = self.workspace.scan_result.as_ref() else {
            return;
        };
        let chain = self.workspace.rules.clone();
        let indices: Vec<usize> = chain
            .iter()
            .enumerate()
            .filter(|(_, r)| r.kind == "llm" && r.enabled)
            .map(|(i, _)| i)
            .collect();
        if indices.is_empty() {
            return;
        }
        let items = scan.items.clone();
        let overrides = self.workspace.plan_overrides.clone();
        let Some(signature) =
            crate::pages::workspace::llm_context_signature(&chain, &overrides, &items)
        else {
            return;
        };
        if self.workspace.llm_signature.as_deref() == Some(signature.as_str())
            && self.workspace.llm_has_result
        {
            return;
        }
        let default_instruction = namecat_core::llm::read_instruction(
            &crate::backend::data_root()
                .join(namecat_core::llm::INSTRUCTION_NAME)
                .to_string_lossy(),
        );
        let root = crate::backend::data_root();
        let config_path = root
            .join(namecat_core::provider::CONFIG_NAME)
            .to_string_lossy()
            .into_owned();
        let secret_path = root
            .join(namecat_core::secrets::SECRET_FILE)
            .to_string_lossy()
            .into_owned();
        let cfg = namecat_core::provider::effective_config(&config_path, &secret_path);
        self.workspace.llm_generation = self.workspace.llm_generation.wrapping_add(1);
        let generation = self.workspace.llm_generation;
        let cancel_token = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.workspace.llm_cancel = cancel_token.clone();
        self.workspace.llm_running = true;
        self.workspace.llm_error = None;
        self.status = format!(
            "正在后台请求 LLM 精简（{} 条规则 / {} 个条目）…",
            indices.len(),
            items.len()
        )
        .into();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let (suggestions, used, errors, unavailable) = cx
                .background_executor()
                .spawn(async move {
                    let mut suggestions: std::collections::HashMap<
                        usize,
                        std::collections::HashMap<String, String>,
                    > = std::collections::HashMap::new();
                    let mut used = 0usize;
                    let mut errors = Vec::new();
                    let mut unavailable = None;
                    for idx in indices {
                        let Some(spec) = crate::backend::rename::build_llm_call(
                            &items,
                            &chain,
                            idx,
                            &overrides,
                            Some(&suggestions),
                        ) else {
                            continue;
                        };
                        if spec.segments.is_empty() {
                            continue;
                        }
                        let instruction = if spec.instruction.trim().is_empty() {
                            default_instruction.clone()
                        } else {
                            spec.instruction
                        };
                        let report = crate::backend::llm_client::suggest_names_with_options_cancel(
                            &cfg,
                            &spec.segments,
                            &instruction,
                            &spec.lang,
                            spec.max_len,
                            &spec.style,
                            Some(cancel_token.as_ref()),
                        );
                        if !report.available {
                            unavailable = Some(report.reason);
                            break;
                        }
                        if report.cancelled {
                            break;
                        }
                        for (item_idx, seg) in &spec.item_segments {
                            if let Some(got) = report.mapping.get(seg) {
                                suggestions
                                    .entry(*item_idx)
                                    .or_default()
                                    .insert(spec.rule_id.clone(), got.clone());
                                used += 1;
                            }
                        }
                        errors.extend(report.errors);
                    }
                    (suggestions, used, errors, unavailable)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.workspace.llm_generation != generation {
                    return;
                }
                this.workspace.llm_running = false;
                if let Some(reason) = unavailable {
                    this.workspace.llm_mapping = None;
                    this.workspace.llm_by_rule.clear();
                    this.workspace.llm_item_by_rule.clear();
                    this.workspace.llm_has_result = false;
                    this.workspace.llm_signature = None;
                    this.workspace.llm_error = Some(reason.clone());
                    this.status = format!("LLM 精简不可用：{reason}").into();
                    cx.notify();
                    return;
                }
                this.workspace.llm_mapping = None;
                this.workspace.llm_by_rule.clear();
                this.workspace.llm_item_by_rule = suggestions;
                this.workspace.llm_has_result = true;
                this.workspace.llm_signature = Some(signature.clone());
                this.workspace.llm_error = if errors.is_empty() {
                    None
                } else {
                    Some(errors.join("；"))
                };
                this.workspace.recompute(cx);
                this.status = llm_refine_status(used, errors.len()).into();
                cx.notify();
            });
        })
        .detach();
    }

    pub fn goto(&mut self, page: Page, cx: &mut Context<Self>) {
        self.dropdown.close();
        self.active = page;
        match page {
            Page::History => {
                self.reload_history(cx);
            }
            Page::Llm => {
                let cancelled = self.llm.reload(cx);
                self.status = if cancelled {
                    "已取消后台测试/拉取等待并重新加载供应商配置".into()
                } else {
                    "就绪".into()
                };
            }
            _ => {}
        }
        cx.notify();
    }

    /// 后台读取两类撤销日志，避免切到执行记录页或撤销后刷新时卡住 UI。
    pub fn reload_history(&mut self, cx: &mut Context<Self>) {
        self.history_generation = self.history_generation.wrapping_add(1);
        let generation = self.history_generation;
        let root = self.history.root.clone();
        cx.spawn(async move |this, cx| {
            let rows = cx
                .background_executor()
                .spawn(async move { crate::backend::history::load_rows(&root) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.history_generation != generation {
                    return;
                }
                this.history.apply_rows(rows);
                if this.history.loaded {
                    this.status = this.history.message.clone().into();
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn request_undo(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(row) = self.history.rows.get(index).cloned() else {
            return;
        };
        let is_extract = row.kind == RecordKind::Extract;
        let kind_name = if is_extract {
            "文件提取"
        } else {
            "文件重命名"
        };
        let tail = if is_extract {
            "只撤销实际执行成功的项；目标被后续修改或原位置已有文件时跳过并报告，不会强制覆盖。撤销失败会保留日志与备份。"
        } else {
            "撤销会把这些对象改回原名；目标已存在时会跳过而不是覆盖。"
        };
        let message = format!(
            "类型：{}\n目标目录：{}\n日志：{}\n执行时间：{}\n可还原 {} 项。\n\n{}",
            kind_name,
            if row.root.is_empty() {
                "未记录"
            } else {
                &row.root
            },
            row.name,
            if row.time.is_empty() {
                "未记录"
            } else {
                &row.time
            },
            row.count,
            tail
        );
        self.pending_undo = Some(PendingUndo {
            index,
            title: if is_extract {
                "撤销文件提取".into()
            } else {
                "撤销重命名".into()
            },
            message,
            is_extract,
        });
        cx.notify();
    }

    fn confirm_undo(&mut self, cx: &mut Context<Self>) {
        let Some(pending) = self.pending_undo.take() else {
            return;
        };
        if self.undo_running {
            self.status = "已有撤销任务正在后台执行".into();
            cx.notify();
            return;
        }
        let Some(row) = self.history.rows.get(pending.index).cloned() else {
            return;
        };
        self.undo_running = true;
        self.status = "正在后台撤销…".into();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let is_extract = pending.is_extract;
            let text = cx
                .background_executor()
                .spawn(async move {
                    if is_extract {
                        match extract_logs::undo_path(std::path::Path::new(&row.path), &NoProgress)
                        {
                            Ok(r) => {
                                let mut text = format!(
                                    "文件提取撤销完成：成功 {} · 跳过 {} · 失败 {} · 恢复目录 {}",
                                    r.succeeded, r.skipped, r.failed, r.restored_dirs
                                );
                                if !r.complete {
                                    text.push_str("（日志与备份已保留，可再次撤销）");
                                }
                                text
                            }
                            Err(err) => format!("撤销失败：{err}"),
                        }
                    } else {
                        let mut progress = |_: usize, _: usize, _: &str| {};
                        match rename_logs::undo(&row.path, &mut progress) {
                            Ok((true, _)) => "重命名撤销完成".into(),
                            Ok((false, errors)) if errors.is_empty() => {
                                "重命名撤销有未完成项".into()
                            }
                            Ok((false, errors)) => format!(
                                "重命名撤销有 {} 处未完成：{}",
                                errors.len(),
                                errors.join("；")
                            ),
                            Err(err) => format!("撤销失败：{err}"),
                        }
                    }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.undo_running = false;
                this.status = text.into();
                this.reload_history(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// 提取页“撤销上次”：后台执行 core undo_latest，不占 UI 线程。
    fn confirm_extract_undo(&mut self, cx: &mut Context<Self>) {
        if self.undo_running {
            self.status = "已有撤销任务正在后台执行".into();
            cx.notify();
            return;
        }
        self.undo_running = true;
        self.status = "正在后台撤销上次提取…".into();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    extract_logs::undo_latest(&crate::backend::data_root_string(), &NoProgress)
                        .map_err(|e| e.to_string())
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.undo_running = false;
                let text = match result {
                    Ok(r) => {
                        let mut msg = format!(
                            "文件提取撤销完成：成功 {} · 跳过 {} · 失败 {} · 恢复目录 {}",
                            r.succeeded, r.skipped, r.failed, r.restored_dirs
                        );
                        if !r.complete {
                            msg.push_str("（日志与备份已保留，可再次撤销）");
                        }
                        this.extract.invalidate_plan(&msg);
                        msg
                    }
                    Err(err) => format!("撤销失败：{err}"),
                };
                this.status = text.into();
                cx.notify();
            });
        })
        .detach();
    }

    /// 冻结当前计划并打开确认框；忙碌或没有 ok 项时不打开。
    pub fn request_workspace_apply(&mut self, cx: &mut Context<Self>) {
        let Some(snapshot) = self.workspace.apply_snapshot() else {
            self.status = if self.workspace.scanning || self.workspace.planning {
                "预览仍在计算，请等待完成后再执行".into()
            } else if self.workspace.executing {
                "已有重命名任务正在执行".into()
            } else {
                "没有可执行的计划".into()
            };
            cx.notify();
            return;
        };
        let ok = snapshot.planned.iter().filter(|p| p.status == "ok").count();
        let skipped = snapshot.planned.len().saturating_sub(ok);
        self.pending_apply = Some(PendingApply {
            count: ok,
            skipped,
            snapshot,
        });
        cx.notify();
    }

    /// 任一模态层打开时屏蔽全局快捷键，避免背景页面在确认过程中被 F5/切页改写。
    fn modal_open(&self) -> bool {
        self.pending_undo.is_some()
            || self.pending_apply.is_some()
            || self.pending_extract_apply
            || self.pending_extract_undo
            || self.help_open
            || self.workspace.rule_picker.is_some()
            || self.workspace.save_preset_open
            || self.workspace.rename_preset_path.is_some()
            || self.workspace.pending_preset_delete.is_some()
            || self.workspace.advanced_open
            || self.workspace.presets_open
    }

    fn confirm_apply(&mut self, cx: &mut Context<Self>) {
        let Some(pending) = self.pending_apply.take() else {
            return;
        };
        if pending.snapshot.revision != self.workspace.plan_revision
            || self.workspace.scanning
            || self.workspace.planning
            || self.workspace.executing
        {
            self.status = "计划或扫描结果已变化，本次确认已失效；请重新预览后再执行".into();
            cx.notify();
            return;
        }
        // 开始执行即冻结当前计划版本；在途 LLM/旧计划任务都被作废，完成后由
        // 后台线程使用快照落盘，不再读取任何可变的界面状态。
        self.workspace.executing = true;
        self.workspace.plan_generation = self.workspace.plan_generation.wrapping_add(1);
        self.workspace.planning = false;
        self.workspace.plan_revision = self.workspace.plan_revision.wrapping_add(1);
        if self.workspace.llm_running {
            self.workspace
                .llm_cancel
                .store(true, std::sync::atomic::Ordering::Relaxed);
            self.workspace.llm_generation = self.workspace.llm_generation.wrapping_add(1);
            self.workspace.llm_running = false;
        }
        let snapshot = pending.snapshot;
        self.status = "正在后台执行重命名…".into();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    crate::backend::rename::apply_plan(
                        &snapshot.root,
                        &snapshot.items,
                        &snapshot.planned,
                        &snapshot.rules,
                        &crate::backend::rename_log_dir().to_string_lossy(),
                    )
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.workspace.executing = false;
                let mut text = if result.failed > 0 {
                    format!(
                        "重命名部分完成：成功 {} · 失败 {}",
                        result.done, result.failed
                    )
                } else if result.done > 0 {
                    format!("重命名完成：成功 {} 项，已写入撤销日志", result.done)
                } else {
                    "没有文件被重命名".to_string()
                };
                if !result.errors.is_empty() {
                    text.push_str(&format!(" · {}", result.errors.join("；")));
                }
                if !result.warning.is_empty() {
                    text.push_str(&format!("（{}）", result.warning));
                }
                let done = result.done;
                let failed = result.failed;
                if done > 0 {
                    this.workspace.scan(cx);
                } else if failed > 0 {
                    // 全失败时磁盘未变，保留原计划；用户可修正占用后重试预览。
                    this.workspace.plan_revision = this.workspace.plan_revision.wrapping_add(1);
                }
                this.status = text.into();
                cx.notify();
            });
        })
        .detach();
    }

    fn header(&self, cx: &mut Context<Self>) -> AnyElement {
        let version = format!("v{}", namecat_core::APP_VER);
        let help = div()
            .id("top-help")
            .size(px(30.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(15.0))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(S2)))
            .on_click(cx.listener(
                |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                    this.help_open = true;
                    cx.notify();
                },
            ))
            .child(icon("help", T2, 17.0));
        div()
            .h(px(HEADER_H))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.0))
            .pl(px(20.0))
            .pr(px(14.0))
            .bg(rgb(WHITE))
            .border_b(px(1.0))
            .border_color(rgb(LINE))
            .child(img("app_icon.png").size(px(26.0)).flex_none())
            .child(
                div()
                    .flex()
                    .items_center()
                    .font_family(FONT)
                    .text_size(px(16.0))
                    .line_height(px(20.0))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(rgb(T1))
                    .child("FileCat"),
            )
            .child(
                div()
                    .h(px(20.0))
                    .flex()
                    .items_center()
                    .px(px(6.0))
                    .rounded(px(R_XS))
                    .bg(rgb(S2))
                    .font_family(FONT)
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .text_color(rgb(T2))
                    .child(version),
            )
            .child(div().flex_1())
            .child(help)
            .into_any_element()
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let nav = [
            ("workspace", "文件重命名", Page::Workspace),
            ("inbox", "文件提取", Page::Extract),
            ("history", "执行记录", Page::History),
            ("spark", "供应商配置", Page::Llm),
        ];
        let mut col = div()
            .w(px(SIDEBAR_W))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .pt(px(10.0))
            .pb(px(10.0))
            .px(px(12.0))
            .bg(rgb(S1))
            .border_r(px(1.0))
            .border_color(rgb(LINE));
        for (icon_name, label, page) in nav {
            let active = self.active == page;
            let bg = if active { BRAND_SOFT } else { S1 };
            let hover_bg = if active { BRAND_SOFT_HI } else { S2 };
            col = col.child(
                div()
                    .id(SharedString::from(format!("nav-{}", page.index())))
                    .h(px(40.0))
                    .w_full()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .pl(px(10.0))
                    .rounded(px(R_CARD))
                    .bg(rgb(bg))
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgb(hover_bg)))
                    .on_click(cx.listener(
                        move |this: &mut FileCatApp,
                              _: &gpui::ClickEvent,
                              _window: &mut Window,
                              cx| {
                            this.goto(page, cx);
                        },
                    ))
                    .child(icon(icon_name, T2, 17.0))
                    .child(
                        div()
                            .font_family(FONT)
                            .text_size(px(16.0))
                            .line_height(px(20.0))
                            .text_color(rgb(if active { BRAND } else { T2 }))
                            .child(label),
                    ),
            );
        }
        col = col.child(div().flex_1());

        // 左下角 LLM 状态气泡：优先反映真实后台测连/拉取状态；从未测过时只显示本机配置态。
        let model = self.llm.cfg.model.trim().to_string();
        let configured = !model.is_empty();
        let display_model = if model.is_empty() {
            "未配置 LLM".to_string()
        } else {
            model.clone()
        };
        let workspace_llm_error = if self.active == Page::Workspace {
            self.workspace
                .llm_error
                .as_ref()
                .filter(|err| !err.starts_with("已取消"))
                .cloned()
        } else {
            None
        };
        let (dot, model_text, detail) = if self.workspace.llm_running {
            (
                BRAND,
                "LLM 精简中…".to_string(),
                "后台批量请求，可在摘要条取消等待".to_string(),
            )
        } else if let Some(err) = workspace_llm_error {
            (ERR, display_model, err)
        } else if self.llm.probing {
            (
                BRAND,
                "正在测试连接…".to_string(),
                "后台请求中，可继续操作".to_string(),
            )
        } else if self.llm.fetching {
            (BRAND, display_model, "正在获取模型列表…".to_string())
        } else if let Some((ok, msg)) = &self.llm.last_test {
            (if *ok { OK_DOT } else { ERR }, display_model, msg.clone())
        } else if configured {
            (WARN, model.clone(), "已配置，尚未测试".to_string())
        } else {
            (
                OFF_DOT,
                "未配置 LLM".to_string(),
                "去「供应商配置」里设置".to_string(),
            )
        };
        col = col.child(
            div()
                .id("llm-bubble")
                .h(px(56.0))
                .w_full()
                .flex_none()
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(3.0))
                .px(px(10.0))
                .rounded(px(8.0))
                .border(px(1.0))
                .border_color(rgb(LINE))
                .bg(rgb(WHITE))
                .cursor_pointer()
                .on_click(cx.listener(
                    |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                        this.goto(Page::Llm, cx);
                    },
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(div().size(px(7.0)).flex_none().rounded_full().bg(rgb(dot)))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .font_family(FONT)
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .text_color(rgb(T1))
                                .child(model_text),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .font_family(FONT)
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .text_color(rgb(T3))
                        .child(detail),
                ),
        );
        col.into_any_element()
    }

    fn statusbar(&self) -> AnyElement {
        div()
            .h(px(STATUS_H))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(14.0))
            .bg(rgb(S1))
            .border_t(px(1.0))
            .border_color(rgb(LINE))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .font_family(FONT)
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .text_color(rgb(T2))
                    .child(self.status.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .font_family(FONT)
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .text_color(rgb(T3))
                    .child(self.status_path.clone()),
            )
            .into_any_element()
    }

    fn confirm_overlay(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.help_open {
            let root = crate::backend::data_root();
            let body = format!(
                "文件都存放在 %APPDATA%\\FileCat 下：\n\n重命名撤销日志：\n{}\n\n文件提取撤销日志：\n{}\n\n预设：\n{}\n\nLLM 要求文件：\n{}\n\n项目主页：https://github.com/Utpop/FileCat",
                crate::backend::rename_log_dir().to_string_lossy(),
                root.join("Extract").join("Rollback_Log").to_string_lossy(),
                root.join("presets").to_string_lossy(),
                root.join(namecat_core::llm::INSTRUCTION_NAME)
                    .to_string_lossy(),
            );
            return div()
                .id("help-overlay")
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x00000055))
                .occlude()
                .child(
                    div()
                        .w(px(620.0))
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .p(px(20.0))
                        .rounded(px(8.0))
                        .bg(rgb(WHITE))
                        .border(px(1.0))
                        .border_color(rgb(LINE))
                        .shadow_lg()
                        .child(text("帮助", 16.0, T1, true))
                        .child(
                            div()
                                .font_family(FONT)
                                .text_size(px(16.0))
                                .line_height(px(24.0))
                                .text_color(rgb(T1))
                                .child(body),
                        )
                        .child(
                            div().flex().justify_end().child(
                                button("help-close", "知道了", ButtonKind::Primary, None, false)
                                    .on_click(cx.listener(
                                        |this: &mut FileCatApp,
                                         _: &gpui::ClickEvent,
                                         _window: &mut Window,
                                         cx| {
                                            this.help_open = false;
                                            cx.notify();
                                        },
                                    )),
                            ),
                        ),
                )
                .into_any_element();
        }
        if self.pending_extract_undo {
            return div()
                .id("extract-undo-overlay")
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x00000055))
                .occlude()
                .child(
                    div()
                        .w(px(540.0))
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .p(px(20.0))
                        .rounded(px(8.0))
                        .bg(rgb(WHITE))
                        .border(px(1.0))
                        .border_color(rgb(LINE))
                        .shadow_lg()
                        .child(text("撤销上次文件提取", 16.0, T1, true))
                        .child(
                            div()
                                .font_family(FONT)
                                .text_size(px(16.0))
                                .line_height(px(24.0))
                                .text_color(rgb(T1))
                                .child("将从提取日志目录读取最新一份仍有效的记录并还原文件。\n\n目标被后续修改或原位置已有文件时会跳过并报告，不会强制覆盖；失败或跳过会保留日志与备份，可稍后重试。"),
                        )
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap(px(8.0))
                                .child(button("extract-undo-cancel", "取消", ButtonKind::Normal, None, false).on_click(
                                    cx.listener(|this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                                        this.pending_extract_undo = false;
                                        cx.notify();
                                    }),
                                ))
                                .child(button("extract-undo-confirm", "撤销上次", ButtonKind::Primary, None, false).on_click(
                                    cx.listener(|this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                                        this.pending_extract_undo = false;
                                        this.confirm_extract_undo(cx);
                                    }),
                                )),
                        ),
                )
                .into_any_element();
        }
        if self.pending_extract_apply {
            let message = "覆盖会替换目标位置的同名文件；执行前会先备份原目标，可在「撤销上次」恢复。\n\n覆盖前会把原目标文件备份到 Extract/Rollback_Log/backups，可通过「撤销上次」恢复。\n\n确定继续吗？";
            return div()
                .id("extract-apply-overlay")
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x00000055))
                .occlude()
                .child(
                    div()
                        .w(px(540.0))
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .p(px(20.0))
                        .rounded(px(8.0))
                        .bg(rgb(WHITE))
                        .border(px(1.0))
                        .border_color(rgb(LINE))
                        .shadow_lg()
                        .child(text("确认危险操作", 16.0, T1, true))
                        .child(
                            div()
                                .font_family(FONT)
                                .text_size(px(16.0))
                                .line_height(px(24.0))
                                .text_color(rgb(T1))
                                .child(message),
                        )
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap(px(8.0))
                                .child(
                                    button(
                                        "extract-apply-cancel",
                                        "取消",
                                        ButtonKind::Normal,
                                        None,
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        |this: &mut FileCatApp,
                                         _: &gpui::ClickEvent,
                                         _window: &mut Window,
                                         cx| {
                                            this.pending_extract_apply = false;
                                            cx.notify();
                                        },
                                    )),
                                )
                                .child(
                                    button(
                                        "extract-apply-confirm",
                                        "开始提取",
                                        ButtonKind::Primary,
                                        None,
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        |this: &mut FileCatApp,
                                         _: &gpui::ClickEvent,
                                         _window: &mut Window,
                                         cx| {
                                            this.pending_extract_apply = false;
                                            let confirmed = true;
                                            match this.extract.start_real(confirmed, cx) {
                                                Ok(()) => this.status = "正在后台执行提取…".into(),
                                                Err(msg) => this.status = msg.into(),
                                            }
                                            cx.notify();
                                        },
                                    )),
                                ),
                        ),
                )
                .into_any_element();
        }
        if let Some(pending) = self.pending_apply.clone() {
            let message = format!(
                "将按当前预览名称真正重命名 {count} 项。\n\n冲突、无效或已跳过的 {skipped} 项不会执行；不会覆盖已有目标，任一步失败会整批回滚。完成前请确认没有程序正在占用这些文件。",
                count = pending.count,
                skipped = pending.skipped
            );
            return div()
                .id("apply-overlay")
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x00000055))
                .occlude()
                .child(
                    div()
                        .w(px(520.0))
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .p(px(20.0))
                        .rounded(px(8.0))
                        .bg(rgb(WHITE))
                        .border(px(1.0))
                        .border_color(rgb(LINE))
                        .shadow_lg()
                        .child(text("执行重命名", 16.0, T1, true))
                        .child(
                            div()
                                .font_family(FONT)
                                .text_size(px(16.0))
                                .line_height(px(24.0))
                                .text_color(rgb(T1))
                                .child(message),
                        )
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap(px(8.0))
                                .child(
                                    button("apply-cancel", "取消", ButtonKind::Normal, None, false)
                                        .on_click(cx.listener(
                                            |this: &mut FileCatApp,
                                             _: &gpui::ClickEvent,
                                             _window: &mut Window,
                                             cx| {
                                                this.pending_apply = None;
                                                cx.notify();
                                            },
                                        )),
                                )
                                .child(
                                    button(
                                        "apply-confirm",
                                        "执行重命名",
                                        ButtonKind::Primary,
                                        None,
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        |this: &mut FileCatApp,
                                         _: &gpui::ClickEvent,
                                         _window: &mut Window,
                                         cx| {
                                            this.confirm_apply(cx);
                                        },
                                    )),
                                ),
                        ),
                )
                .into_any_element();
        }
        let Some(pending) = self.pending_undo.as_ref() else {
            return div().into_any_element();
        };
        let title = pending.title.clone();
        let message = pending.message.clone();
        div()
            .id("undo-overlay")
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000055))
            .occlude()
            .child(
                div()
                    .w(px(520.0))
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .p(px(20.0))
                    .rounded(px(8.0))
                    .bg(rgb(WHITE))
                    .border(px(1.0))
                    .border_color(rgb(LINE))
                    .shadow_lg()
                    .child(text(title, 16.0, T1, true))
                    .child(
                        div()
                            .font_family(FONT)
                            .text_size(px(16.0))
                            .line_height(px(24.0))
                            .text_color(rgb(T1))
                            .child(message),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(8.0))
                            .child(
                                button("undo-cancel", "取消", ButtonKind::Normal, None, false)
                                    .on_click(cx.listener(
                                        |this: &mut FileCatApp,
                                         _: &gpui::ClickEvent,
                                         _window: &mut Window,
                                         cx| {
                                            this.pending_undo = None;
                                            cx.notify();
                                        },
                                    )),
                            )
                            .child(
                                button("undo-confirm", "确定", ButtonKind::Primary, None, false)
                                    .on_click(cx.listener(
                                        |this: &mut FileCatApp,
                                         _: &gpui::ClickEvent,
                                         _window: &mut Window,
                                         cx| {
                                            this.confirm_undo(cx);
                                        },
                                    )),
                            ),
                    ),
            )
            .into_any_element()
    }
}

impl FileCatApp {
    /// 统一处理工具栏/提取/供应商页下拉的最终选项（规则属性由 workspace 自管）。
    fn choose_dropdown(&mut self, id: &'static str, value: &str, cx: &mut Context<Self>) {
        match id {
            "ws-only" => {
                if let Ok(i) = value.parse::<usize>() {
                    self.workspace.only_idx = i;
                    self.workspace.scan_result = None;
                    self.workspace.scanned = 0;
                }
            }
            "ws-sort" => {
                if let Ok(i) = value.parse::<usize>() {
                    self.workspace.sort_idx = i;
                    if self.workspace.scan_result.is_some() {
                        self.workspace.scan(cx);
                    }
                }
            }
            "ex-mode" => {
                if let Ok(i) = value.parse::<usize>() {
                    if self.extract.mode_idx != i {
                        self.extract.mode_idx = i;
                        self.extract.invalidate_plan("选项已改动，请重新扫描预览");
                    }
                }
            }
            "ex-depth" => {
                if let Ok(i) = value.parse::<usize>() {
                    if self.extract.depth_idx != i {
                        self.extract.depth_idx = i;
                        self.extract.invalidate_plan("选项已改动，请重新扫描预览");
                    }
                }
            }
            "ex-conflict" => {
                if let Ok(i) = value.parse::<usize>() {
                    if self.extract.conflict_idx != i {
                        self.extract.conflict_idx = i;
                        self.extract.invalidate_plan("选项已改动，请重新扫描预览");
                    }
                }
            }
            "llm-protocol" => {
                self.llm.cfg.protocol = value.to_string();
                self.llm.mark_config_changed();
            }
            "llm-preset" => {
                let Some(preset) = namecat_core::provider::PROVIDER_PRESETS
                    .iter()
                    .find(|preset| preset.key == value)
                else {
                    return;
                };
                namecat_core::provider::apply_preset(&mut self.llm.cfg, preset.key);
                if preset.key != namecat_core::provider::DEFAULT_PRESET {
                    self.llm.cfg.name = preset.label.to_string();
                }
                let (name, base, models_url) = (
                    self.llm.cfg.name.clone(),
                    self.llm.cfg.base_url.clone(),
                    self.llm.cfg.models_url.clone(),
                );
                // 程序性回填三个输入，不把回填误判为新一轮用户编辑。
                self.llm.suppress_dirty_notifications = 3;
                self.llm
                    .name_input
                    .update(cx, |input, cx| input.set_text(name, cx));
                self.llm
                    .base_url_input
                    .update(cx, |input, cx| input.set_text(base, cx));
                self.llm
                    .models_url_input
                    .update(cx, |input, cx| input.set_text(models_url, cx));
                self.llm.mark_config_changed();
            }
            "llm-model" => {
                if self.llm.cfg.models.iter().any(|model| model == value) {
                    self.llm.cfg.model = value.to_string();
                    self.llm.mark_config_changed();
                }
            }
            _ => {}
        }
    }

    fn dropdown_overlay(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(open) = self.dropdown.open.clone() else {
            return div().into_any_element();
        };
        let menu = div()
            .id("global-dropdown-menu")
            .w(px(open.width))
            .max_h(px(310.0))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .p(px(4.0))
            .rounded(px(R_SM))
            .bg(rgb(WHITE))
            .border(px(1.0))
            .border_color(rgb(LINE2))
            .shadow_lg()
            .occlude()
            .children(open.items.iter().enumerate().map(|(i, item)| {
                let active = open
                    .selected
                    .as_deref()
                    .is_some_and(|selected| selected == item.value);
                let id = open.id;
                let value = item.value.clone();
                let label = item.label.clone();
                div()
                    .id(SharedString::from(format!("global-dropdown-item-{i}-{id}")))
                    .h(px(32.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(10.0))
                    .rounded(px(R_XS))
                    .bg(rgb(if active { BRAND_SOFT } else { WHITE }))
                    .hover(|s| s.bg(rgb(BRAND_SOFT_HI)))
                    .cursor_pointer()
                    .on_click(cx.listener(
                        move |this: &mut FileCatApp,
                              _: &gpui::ClickEvent,
                              _window: &mut Window,
                              cx| {
                            cx.stop_propagation();
                            this.dropdown.close();
                            this.choose_dropdown(id, &value, cx);
                            cx.notify();
                        },
                    ))
                    .child(text(label, 12.0, if active { BRAND } else { T1 }, active))
                    .when(active, |d| {
                        d.child(div().flex_1()).child(icon("check", BRAND, 13.0))
                    })
            }));
        let floating =
            gpui::deferred(gpui::anchored().position(open.at).child(menu)).with_priority(25);
        div()
            .id("global-dropdown-dismiss")
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .size_full()
            .occlude()
            .on_click(cx.listener(
                |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                    this.dropdown.close();
                    cx.notify();
                },
            ))
            .child(floating)
            .into_any_element()
    }
}

impl Render for FileCatApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.initial_focus_done {
            self.initial_focus_done = true;
            window.focus(&self.focus_handle, cx);
        }
        if self.active == Page::Llm {
            self.llm.sync_from_inputs(cx);
        }
        let page: AnyElement = match self.active {
            Page::Workspace => self.workspace.render(cx),
            Page::Extract => self.extract.render(cx),
            Page::History => self.history.render(cx),
            Page::Llm => self.llm.render(cx),
        };
        let header = self.header(cx);
        let sidebar = self.sidebar(cx);
        let statusbar = self.statusbar();
        let overlay = self.confirm_overlay(cx);
        let main = div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(
                |this: &mut FileCatApp, event: &gpui::KeyDownEvent, _window: &mut Window, cx| {
                    if this.modal_open() {
                        return;
                    }
                    let key = event.keystroke.key.as_str();
                    match root_shortcut(
                        key,
                        event.keystroke.modifiers.control,
                        this.active,
                        this.workspace.preview_focus,
                    ) {
                        Some(RootShortcut::Goto(page)) => {
                            this.goto(page, cx);
                        }
                        Some(RootShortcut::RescanWorkspace) => {
                            this.workspace.root =
                                this.workspace.path_input.read(cx).text().trim().to_string();
                            this.status_path = this.workspace.root.clone().into();
                            this.workspace.scan(cx);
                        }
                        Some(RootShortcut::ConfirmWorkspaceApply) => {
                            this.request_workspace_apply(cx);
                        }
                        Some(RootShortcut::RestoreWorkspacePreview) => {
                            this.workspace.preview_focus = false;
                            this.status = "已还原预览布局".into();
                            cx.notify();
                        }
                        None => {}
                    }
                },
            ))
            .bg(rgb(WHITE))
            .font_family(FONT)
            .text_size(px(12.0))
            .text_color(rgb(T1))
            .child(header)
            .child(
                div().flex_1().min_h(px(0.0)).flex().child(sidebar).child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .min_h(px(0.0))
                        .h_full()
                        .bg(rgb(WHITE))
                        .child(page),
                ),
            )
            .child(statusbar)
            .child(overlay);
        div()
            .relative()
            .size_full()
            .child(main)
            .child(self.dropdown_overlay(cx))
    }
}
