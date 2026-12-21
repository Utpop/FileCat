//! 执行记录页（纯 Rust GPUI）：真实读取两类撤销日志，列宽与对齐逐项对齐 Python 版。

use gpui::prelude::*;
use gpui::{AnyElement, Context, ScrollHandle, SharedString, Window, div, px, rgb};

use crate::app::FileCatApp;
use crate::backend::history::{HistoryFileDetail, HistoryRow, RecordKind, load_details, load_rows};
use crate::theme::*;
use crate::widgets::*;

const HEAD_PAD: f32 = 14.0;
const SCROLL_PAD: f32 = 10.0;
const ACT_PAD: f32 = 44.0;
const LOG_W: f32 = 200.0;
const ACT_W: f32 = 90.0;
const COUNT_W: f32 = 96.0;
const KIND_W: f32 = 84.0;
const TIME_W: f32 = 150.0;
const CHEV_W: f32 = 24.0;
const RES_MIN: f32 = 40.0;
const RES_MAX: f32 = 200.0;
const RES_PAD: f32 = 16.0;

/// 近似 Python `QFontMetrics.horizontalAdvance` 的 12px 字体宽度：中文/全角约 12px，
/// ASCII 字母数字约 7px，空白约 3.3px，窄标点约 4px。仅用于结果列随内容定宽。
pub fn estimate_history_text_width(text: &str) -> f32 {
    text.chars()
        .map(|ch| {
            if ch.is_whitespace() {
                3.3
            } else if ch.is_ascii() {
                if ch.is_ascii_alphanumeric() { 7.0 } else { 4.0 }
            } else {
                12.0
            }
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result_width_uses_mixed_cjk_ascii_advance_and_clamps() {
        assert_eq!(history_result_width(std::iter::empty()), RES_MIN);
        let short = history_result_width(["成功"].into_iter());
        let digits = history_result_width(["成功 12776"].into_iter());
        assert!(digits > short, "digits widen the result column");
        assert_eq!(digits, 79.0, "24 + 3.3 + 35 + 16 = 78.3 rounded up");
        let long = "很长的结果".repeat(20);
        let capped = history_result_width([long.as_str()].into_iter());
        assert_eq!(capped, RES_MAX);
        assert!(estimate_history_text_width("abc") > estimate_history_text_width("中"));
    }

    #[test]
    fn undone_extract_empty_detail_is_not_described_as_corrupt() {
        let undone = empty_detail_message(true, "已撤销");
        assert!(undone.contains("已撤销") && undone.contains("已恢复"));
        assert!(!undone.contains("损坏"));
        let broken = empty_detail_message(false, "已撤销");
        assert!(broken.contains("损坏"));
        let extract_broken = empty_detail_message(true, "成功");
        assert!(extract_broken.contains("损坏"));
    }
}

pub fn history_result_width<'a>(texts: impl Iterator<Item = &'a str>) -> f32 {
    let width = texts
        .map(estimate_history_text_width)
        .fold(0.0_f32, f32::max);
    (width + RES_PAD).clamp(RES_MIN, RES_MAX).ceil()
}

pub fn empty_detail_message(is_extract: bool, result_text: &str) -> &'static str {
    if is_extract && result_text == "已撤销" {
        "该提取记录已撤销：原目录与文件已恢复，日志中的执行明细已清空，不再可撤销。"
    } else {
        "这条日志没有可展示的文件明细（可能已损坏、缺失或不含数据）"
    }
}

pub struct HistoryPage {
    pub rows: Vec<HistoryRow>,
    pub root: String,
    pub message: String,
    pub loaded: bool,
    pub expanded: std::collections::HashSet<String>,
    pub details: std::collections::HashMap<String, Vec<HistoryFileDetail>>,
    pub rows_scroll: ScrollHandle,
}

impl HistoryPage {
    pub fn new() -> Self {
        Self {
            rows: Vec::new(),
            root: String::new(),
            message: String::new(),
            loaded: false,
            expanded: std::collections::HashSet::new(),
            details: std::collections::HashMap::new(),
            rows_scroll: ScrollHandle::new(),
        }
    }

    fn toggle_detail(&mut self, path: &str) {
        if self.expanded.remove(path) {
            return;
        }
        let row = self.rows.iter().find(|r| r.path == path).cloned();
        let list = row.as_ref().map(load_details).unwrap_or_default();
        self.details.insert(path.to_string(), list);
        self.expanded.insert(path.to_string());
    }

    pub fn reload(&mut self) {
        self.rows = load_rows(&self.root);
        // 刷新/撤销后保留仍存在的展开行，但明细必须从最新日志重新读取，避免显示旧状态。
        self.expanded
            .retain(|path| self.rows.iter().any(|row| &row.path == path));
        self.details.retain(|path, _| self.expanded.contains(path));
        for path in &self.expanded {
            if let Some(row) = self.rows.iter().find(|row| &row.path == path) {
                self.details.insert(path.clone(), load_details(row));
            }
        }
        self.loaded = true;
        let n_rename = self
            .rows
            .iter()
            .filter(|r| r.kind == RecordKind::Rename)
            .count();
        let n_extract = self.rows.len() - n_rename;
        self.message = format!(
            "已读取 {} 份记录（重命名 {} · 文件提取 {}）",
            self.rows.len(),
            n_rename,
            n_extract
        );
    }

    fn res_width(&self) -> f32 {
        history_result_width(self.rows.iter().map(|row| row.result_text.as_str()))
    }

    fn header(&self) -> AnyElement {
        let res_w = self.res_width();
        let head_plain = |label: &'static str, w: f32| {
            div()
                .w(px(w))
                .flex_none()
                .h_full()
                .flex()
                .items_center()
                .overflow_hidden()
                .whitespace_nowrap()
                .font_family(FONT)
                .text_size(px(12.0))
                .text_color(rgb(T1))
                .child(label)
        };
        let kind_head = div()
            .w(px(KIND_W))
            .flex_none()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .font_family(FONT)
            .text_size(px(12.0))
            .text_color(rgb(T1))
            .child("类型");
        let dir_head = div()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .flex()
            .items_center()
            .pl(px(12.0))
            .overflow_hidden()
            .whitespace_nowrap()
            .font_family(FONT)
            .text_size(px(12.0))
            .text_color(rgb(T1))
            .child("目标目录");
        let count_head = div()
            .w(px(COUNT_W))
            .flex_none()
            .h_full()
            .flex()
            .items_center()
            .pr(px(16.0))
            .font_family(FONT)
            .text_size(px(12.0))
            .text_color(rgb(T1))
            .child("数量");
        let res_head = head_plain("结果", res_w);
        let log_head = head_plain("日志文件", LOG_W);
        let act_head = div()
            .w(px(ACT_W))
            .flex_none()
            .h_full()
            .flex()
            .items_center()
            .justify_end()
            .pr(px(ACT_PAD))
            .font_family(FONT)
            .text_size(px(12.0))
            .text_color(rgb(T1))
            .child("操作");
        div()
            .h_full()
            .flex()
            .items_center()
            .pl(px(HEAD_PAD))
            .pr(px(HEAD_PAD + SCROLL_PAD))
            .child(div().w(px(CHEV_W)).flex_none())
            .child(head_plain("执行时间", TIME_W))
            .child(kind_head)
            .child(dir_head)
            .child(count_head)
            .child(res_head)
            .child(log_head)
            .child(act_head)
            .into_any_element()
    }

    fn row(
        &self,
        index: usize,
        row: &HistoryRow,
        res_w: f32,
        cx: &mut Context<FileCatApp>,
    ) -> AnyElement {
        let is_extract = row.kind == RecordKind::Extract;
        let kind_badge = badge(
            if is_extract {
                "文件提取"
            } else {
                "文件重命名"
            },
            if is_extract { Tone::Info } else { Tone::Ok },
        );
        let kind_box = div()
            .w(px(KIND_W))
            .flex_none()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .child(kind_badge);
        let target = row.root.clone();
        let log_name = row.name.clone();
        let act: AnyElement = if row.can_undo {
            div()
                .id(SharedString::from(format!("hist-undo-{index}")))
                .cursor_pointer()
                .font_family(FONT)
                .text_size(px(12.0))
                .line_height(px(16.0))
                .text_color(rgb(T1))
                .hover(|s| s.text_color(rgb(BRAND)))
                .on_click(cx.listener(
                    move |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                        cx.stop_propagation();
                        this.request_undo(index, cx);
                    },
                ))
                .child("撤销")
                .into_any_element()
        } else {
            text("—", 12.0, T4, false).into_any_element()
        };
        let expanded = self.expanded.contains(&row.path);
        let path_for_click = row.path.clone();
        let main = div()
            .id(SharedString::from(format!("hist-row-{index}")))
            .h(px(52.0))
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .pl(px(HEAD_PAD))
            .pr(px(HEAD_PAD))
            .border_b(px(1.0))
            .border_color(rgb(0xF0F0F0))
            .hover(|s| s.bg(rgb(S1)))
            .cursor_pointer()
            .on_click(cx.listener(
                move |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                    this.history.toggle_detail(&path_for_click);
                    cx.notify();
                },
            ))
            .child(
                div()
                    .w(px(CHEV_W))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(if expanded { "down" } else { "right" }, T3, 13.0)),
            )
            .child(
                div()
                    .w(px(TIME_W))
                    .flex_none()
                    .flex()
                    .items_center()
                    .font_family(FONT)
                    .text_size(px(12.0))
                    .text_color(rgb(T1))
                    .child(row.time.clone()),
            )
            .child(kind_box)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .items_center()
                    .pl(px(12.0))
                    .pr(px(16.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .font_family(FONT)
                    .text_size(px(12.0))
                    .text_color(rgb(T1))
                    .child(target),
            )
            .child(
                div()
                    .w(px(COUNT_W))
                    .flex_none()
                    .flex()
                    .items_center()
                    .pr(px(16.0))
                    .font_family(FONT)
                    .text_size(px(12.0))
                    .text_color(rgb(T2))
                    .child(format!("{} 项", row.count)),
            )
            .child(
                div()
                    .w(px(res_w))
                    .flex_none()
                    .flex()
                    .items_center()
                    .font_family(FONT)
                    .text_size(px(12.0))
                    .text_color(rgb(row.result_color))
                    .child(row.result_text.clone()),
            )
            .child(
                div()
                    .w(px(LOG_W))
                    .flex_none()
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .font_family(FONT)
                    .text_size(px(11.0))
                    .text_color(rgb(T2))
                    .child(log_name),
            )
            .child(
                div()
                    .w(px(ACT_W))
                    .flex_none()
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_end()
                    .pr(px(ACT_PAD))
                    .child(act),
            )
            .into_any_element();
        if !expanded {
            return main;
        }
        let details = self.details.get(&row.path);
        let empty_detail = empty_detail_message(is_extract, &row.result_text);
        let panel = div()
            .id(SharedString::from(format!("hist-detail-{index}")))
            .w_full()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .px(px(HEAD_PAD + CHEV_W))
            .py(px(10.0))
            .bg(rgb(S2))
            .border_b(px(1.0))
            .border_color(rgb(LINE))
            .when(details.is_none_or(|v| v.is_empty()), |d| {
                d.child(text(empty_detail, 12.0, T2, false))
            })
            .children(
                details
                    .into_iter()
                    .flatten()
                    .take(300)
                    .enumerate()
                    .map(|(i, item)| {
                        div()
                            .id(SharedString::from(format!("hist-detail-{index}-{i}")))
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .p(px(8.0))
                            .rounded(px(R_XS))
                            .border(px(1.0))
                            .border_color(rgb(LINE))
                            .bg(rgb(WHITE))
                            .child(text(
                                format!("{}  {}  →  {}", i + 1, item.from, item.to),
                                12.0,
                                T1,
                                false,
                            ))
                            .child(text(
                                if item.note.is_empty() {
                                    item.status.clone()
                                } else {
                                    format!("{} · {}", item.status, item.note)
                                },
                                11.0,
                                T2,
                                false,
                            ))
                    }),
            );
        let limited = details.is_some_and(|v| v.len() > 300);
        let panel = panel.when(limited, |d| {
            d.child(text(
                "明细超过 300 条，仅显示前 300 条；完整内容请打开日志文件。",
                11.0,
                T3,
                false,
            ))
        });
        div()
            .id(SharedString::from(format!("hist-block-{index}")))
            .flex_none()
            .flex()
            .flex_col()
            .child(main)
            .child(panel)
            .into_any_element()
    }

    pub fn render(&mut self, cx: &mut Context<FileCatApp>) -> AnyElement {
        let refresh = button(
            "hist-refresh",
            "刷新",
            ButtonKind::Normal,
            Some("refresh"),
            false,
        )
        .on_click(cx.listener(
            |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                this.history.reload();
                let msg = this.history.message.clone();
                this.status = msg.into();
                cx.notify();
            },
        ));
        let open_btn = button(
            "hist-open",
            "打开日志目录",
            ButtonKind::Normal,
            Some("open"),
            false,
        )
        .on_click(cx.listener(
            |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, _cx| {
                let dir = crate::backend::rename_log_dir();
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::process::Command::new("explorer").arg(&dir).spawn();
                this.status = "已打开日志目录".into();
            },
        ));
        let head = page_head(
            "执行记录",
            "同时列出重命名与文件提取两类记录；各自独立撤销，互不干扰",
            [refresh.into_any_element(), open_btn.into_any_element()],
        );

        let n_rename = self
            .rows
            .iter()
            .filter(|r| r.kind == RecordKind::Rename)
            .count();
        let n_extract = self.rows.len() - n_rename;
        let scope = if self.root.is_empty() {
            "全部目录"
        } else {
            "当前目录"
        };
        let meta_text = format!(
            "{} · 共 {} 条（重命名 {} · 提取 {}）",
            scope,
            self.rows.len(),
            n_rename,
            n_extract
        );
        let all_btn =
            button("hist-all", "全部目录", ButtonKind::Mid, None, false).on_click(cx.listener(
                |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                    this.history.root.clear();
                    this.history.reload();
                    let msg = this.history.message.clone();
                    this.status = msg.into();
                    cx.notify();
                },
            ));
        let pick_btn =
            button("hist-pick", "选择目录", ButtonKind::Mid, None, false).on_click(cx.listener(
                |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        this.history.root = dir.to_string_lossy().into_owned();
                        this.history.reload();
                        let msg = this.history.message.clone();
                        this.status = msg.into();
                        cx.notify();
                    }
                },
            ));
        let use_ws = button("hist-use-ws", "用工作台目录", ButtonKind::Mid, None, false).on_click(
            cx.listener(
                |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                    let root = this.workspace.root.trim().to_string();
                    if root.is_empty() {
                        this.history.message = "工作台还没有选择目录".into();
                        this.status = "工作台还没有选择目录".into();
                    } else {
                        this.history.root = root;
                        this.history.reload();
                        let msg = this.history.message.clone();
                        this.status = msg.into();
                    }
                    cx.notify();
                },
            ),
        );
        let path_label = if self.root.is_empty() {
            "全部目录".to_string()
        } else {
            self.root.clone()
        };
        let dirbar = div()
            .h(px(48.0))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.0))
            .px(px(12.0))
            .bg(rgb(S1))
            .border(px(1.0))
            .border_color(rgb(LINE))
            .rounded(px(R_CARD))
            .child(icon("folder", T2, 15.0))
            .child(
                div()
                    .w(px(240.0))
                    .flex_none()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .font_family(FONT)
                    .text_size(px(12.0))
                    .text_color(rgb(T1))
                    .child(path_label),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .font_family(FONT)
                    .text_size(px(11.0))
                    .text_color(rgb(T3))
                    .child(meta_text),
            )
            .child(div().flex_1())
            .child(all_btn)
            .child(pick_btn)
            .child(use_ws);

        let notice: AnyElement = if self.rows.is_empty() {
            let msg = if self.loaded && !self.message.is_empty() {
                self.message.clone()
            } else {
                format!(
                    "两类日志都存放在 {} 下（Name_backup / Extract\\Rollback_Log）；合并展示，撤销各自走对应引擎",
                    crate::backend::data_root().to_string_lossy()
                )
            };
            div()
                .h(px(34.0))
                .flex_none()
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(12.0))
                .rounded(px(R_CARD))
                .bg(rgb(INFO_BG))
                .child(icon("info", INFO, 15.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .font_family(FONT)
                        .text_size(px(12.0))
                        .text_color(rgb(INFO))
                        .child(msg),
                )
                .child(icon("x", INFO, 13.0))
                .into_any_element()
        } else {
            div().into_any_element()
        };

        let res_w = self.res_width();
        let rows: AnyElement = if self.rows.is_empty() {
            div()
                .flex_1()
                .min_h(px(0.0))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .child(icon("inbox", 0xC4C4C4, 40.0))
                .child(text(
                    if self.root.is_empty() {
                        "还没有执行记录；执行一次重命名或文件提取后会出现在这里。"
                    } else {
                        "这个目录里还没有执行记录。"
                    },
                    12.0,
                    T3,
                    false,
                ))
                .into_any_element()
        } else {
            div()
                .relative()
                .flex_1()
                .min_h(px(0.0))
                .w_full()
                .flex()
                .flex_col()
                .child(
                    div()
                        .id("hist-rows")
                        .flex_1()
                        .min_h(px(0.0))
                        .w_full()
                        .overflow_y_scroll()
                        .track_scroll(&self.rows_scroll)
                        .children(
                            self.rows
                                .iter()
                                .enumerate()
                                .map(|(i, r)| self.row(i, r, res_w, cx)),
                        ),
                )
                .child(crate::scrollbar::vertical(&self.rows_scroll))
                .into_any_element()
        };

        let foot_left = format!(
            "共 {} 条记录（重命名 {} · 文件提取 {}）· 撤销各自走对应引擎，不互相覆盖",
            self.rows.len(),
            n_rename,
            n_extract
        );
        let card = div()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .bg(rgb(WHITE))
            .border(px(1.0))
            .border_color(rgb(LINE))
            .rounded(px(R_CARD))
            .overflow_hidden()
            .child(div().h(px(36.0)).flex_none().child(self.header()))
            .child(hline(LINE))
            .child(rows)
            .child(hline(LINE))
            .child(
                div()
                    .h(px(44.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(14.0))
                    .bg(rgb(S1))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .font_family(FONT)
                            .text_size(px(12.0))
                            .text_color(rgb(T2))
                            .child(foot_left),
                    )
                    .child(text(
                        "%APPDATA%\\FileCat 下 Name_backup 与 Extract\\Rollback_Log",
                        11.0,
                        T3,
                        false,
                    )),
            );

        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(GAP))
            .px(px(MARGIN_X))
            .pt(px(MARGIN_T))
            .pb(px(MARGIN_B))
            .child(head)
            .child(notice)
            .child(dirbar)
            .child(card)
            .into_any_element()
    }
}
