//! 文件重命名工作台（纯 Rust GPUI）：布局、令牌、文案与 Python `ui/pages/workspace.py` 对照。

use gpui::prelude::*;
use gpui::{AnyElement, Context, SharedString, Window, div, px, rgb};

use crate::app::FileCatApp;
use crate::theme::*;
use crate::widgets::*;

pub const ONLY_LABELS: [&str; 5] = [
    "所有文件类型",
    "仅文件夹",
    "仅图片",
    "仅视频",
    "图片 + 视频",
];

pub struct WorkspacePage {
    pub root: String,
    pub only_idx: usize,
    pub recursive: bool,
    pub include_hidden: bool,
    pub scanned: usize,
}

impl WorkspacePage {
    pub fn new(root: String) -> Self {
        Self {
            root,
            only_idx: 0,
            recursive: true,
            include_hidden: false,
            scanned: 0,
        }
    }

    fn toolbar(&self, cx: &mut Context<FileCatApp>) -> AnyElement {
        let has_root = !self.root.trim().is_empty();
        let path_text: SharedString = if has_root {
            self.root.clone().into()
        } else {
            "选择要处理的文件夹…".into()
        };
        let path = input_shell(None, 36.0, Some("folder"), path_text, !has_root);

        let row1 = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(path)
            .child(
                button("ws-pick", "选择目录…", ButtonKind::Normal, None, false).on_click(
                    cx.listener(
                        |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                let root = dir.to_string_lossy().into_owned();
                                this.workspace.root = root.clone();
                                this.status_path = root.clone().into();
                                this.status = "已选择目录，等待扫描".into();
                                crate::backend::prefs::save_last_root(&root);
                                cx.notify();
                            }
                        },
                    ),
                ),
            )
            .child(
                button("ws-scan", "开始扫描", ButtonKind::Cta, Some("scan"), false).on_click(
                    cx.listener(
                        |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                            this.workspace.scan_placeholder(cx);
                        },
                    ),
                ),
            );

        let only =
            select_box("ws-only", ONLY_LABELS[self.only_idx], 148.0, 32.0).on_click(cx.listener(
                |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                    this.workspace.only_idx = (this.workspace.only_idx + 1) % ONLY_LABELS.len();
                    cx.notify();
                },
            ));
        let recursive = div()
            .id("ws-recursive")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .cursor_pointer()
            .on_click(cx.listener(
                |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                    this.workspace.recursive = !this.workspace.recursive;
                    cx.notify();
                },
            ))
            .child(checkbox(self.recursive))
            .child(text("包含子文件夹", 12.0, T1, false));
        let hidden = div()
            .id("ws-hidden")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .cursor_pointer()
            .on_click(cx.listener(
                |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                    this.workspace.include_hidden = !this.workspace.include_hidden;
                    cx.notify();
                },
            ))
            .child(checkbox(self.include_hidden))
            .child(text("包含隐藏项", 12.0, T1, false));
        let advanced = div()
            .id("ws-advanced")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .cursor_pointer()
            .hover(|s| s.opacity(0.75))
            .child(text("高级筛选", 12.0, T2, false))
            .child(icon("right", T2, 12.0));

        let row2 = div()
            .flex()
            .items_center()
            .gap(px(16.0))
            .child(only)
            .child(recursive)
            .child(hidden)
            .child(advanced)
            .child(div().flex_1())
            .child(text(format!("已扫描 {} 项", self.scanned), 11.0, T3, false));

        div()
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
            .child(row2)
            .into_any_element()
    }

    fn rules(&self, cx: &mut Context<FileCatApp>) -> AnyElement {
        let rules_card = div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .p(px(12.0))
            .gap(px(8.0))
            .bg(rgb(WHITE))
            .border(px(1.0))
            .border_color(rgb(LINE))
            .rounded(px(R_CARD))
            .child(
                div()
                    .h(px(26.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(text("规则链", 13.0, T1, false))
                    .child(badge("0 条", Tone::Muted))
                    .child(div().flex_1())
                    .child(
                        button(
                            "ws-add-rule",
                            "添加规则",
                            ButtonKind::SmBrand,
                            Some("plus"),
                            false,
                        )
                        .on_click(cx.listener(
                            |this: &mut FileCatApp,
                             _: &gpui::ClickEvent,
                             _window: &mut Window,
                             cx| {
                                this.workspace.scan_placeholder(cx);
                            },
                        )),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .flex()
                    .flex_col()
                    .bg(rgb(0xF7F7F7))
                    .border(px(1.0))
                    .border_color(rgb(LINE))
                    .rounded(px(8.0))
                    .child(empty_state(
                        "doc",
                        "还没有规则",
                        "点右上角「添加规则」，或从预设加载一组规则。",
                    )),
            );

        let props_card = div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .p(px(12.0))
            .gap(px(10.0))
            .bg(rgb(WHITE))
            .border(px(1.0))
            .border_color(rgb(LINE))
            .rounded(px(R_CARD))
            .child(
                div()
                    .h(px(26.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .child(text("规则属性", 13.0, T1, false)),
            )
            .child(empty_state(
                "pencil",
                "还没有选中规则",
                "在左边点一条规则，这里就会展示它的参数。",
            ));

        div()
            .h(px(240.0))
            .flex_none()
            .flex()
            .gap(px(12.0))
            .child(rules_card)
            .child(props_card)
            .into_any_element()
    }

    fn preview(&self, cx: &mut Context<FileCatApp>) -> AnyElement {
        let sort = select_box("ws-sort", "路径（先目录后名称）", 200.0, 26.0);
        let expand_btn = div()
            .id("ws-expand")
            .size(px(26.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(R_SM))
            .border(px(1.0))
            .border_color(rgb(LINE))
            .bg(rgb(WHITE))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(S1)))
            .child(icon("expand", T1, 14.0));
        let head = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.0))
            .py(px(7.0))
            .child(text("预览", 13.0, T1, false))
            .child(div().flex_1())
            .child(text("排序方式", 11.0, T2, false))
            .child(sort)
            .child(div().w(px(8.0)))
            .child(button(
                "ws-all",
                "全选",
                ButtonKind::SmSoft,
                Some("check_square"),
                true,
            ))
            .child(button(
                "ws-none",
                "全不选",
                ButtonKind::SmSoft,
                Some("square"),
                true,
            ))
            .child(expand_btn);

        let zone = div()
            .id("ws-dropzone")
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .bg(rgb(0xF7F7F7))
            .border(px(1.0))
            .border_color(rgb(LINE))
            .rounded(px(8.0))
            .on_click(cx.listener(
                |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                    this.workspace.scan_placeholder(cx);
                },
            ))
            .child(empty_state(
                "inbox",
                "拖入文件或文件夹开始",
                "把文件/文件夹拖到这里，或点工具栏的「选择目录…」。然后 F5 先扫描清单，再回来加规则。",
            ));

        div()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .px(px(12.0))
            .pb(px(12.0))
            .bg(rgb(WHITE))
            .border(px(1.0))
            .border_color(rgb(LINE))
            .rounded(px(R_CARD))
            .child(head)
            .child(zone)
            .into_any_element()
    }

    fn summary(&self, cx: &mut Context<FileCatApp>) -> AnyElement {
        let chips = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(chip("对象总数", 0, Tone::Info))
            .child(chip("待重命名", 0, Tone::Ok))
            .child(chip("名称未变", 0, Tone::Muted))
            .child(chip("冲突", 0, Tone::Warn))
            .child(chip("无效", 0, Tone::Err))
            .child(chip("已跳过", 0, Tone::Info));
        let preview = button("ws-preview", "预览变更", ButtonKind::Normal, None, false).on_click(
            cx.listener(
                |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                    this.workspace.scan_placeholder(cx);
                },
            ),
        );
        div()
            .h(px(50.0))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(12.0))
            .bg(rgb(WHITE))
            .border(px(1.0))
            .border_color(rgb(LINE))
            .rounded(px(R_CARD))
            .child(chips)
            .child(div().flex_1())
            .child(preview)
            .child(button("ws-csv", "导出 CSV", ButtonKind::Normal, None, true))
            .child(button(
                "ws-apply",
                "执行重命名",
                ButtonKind::Cta,
                Some("play"),
                true,
            ))
            .into_any_element()
    }

    pub fn scan_placeholder(&mut self, cx: &mut Context<FileCatApp>) {
        let _ = cx;
    }

    pub fn render(&self, cx: &mut Context<FileCatApp>) -> AnyElement {
        let load = button(
            "ws-load",
            "加载预设",
            ButtonKind::Normal,
            Some("arrdown"),
            false,
        );
        let save = button(
            "ws-save",
            "保存为预设",
            ButtonKind::Normal,
            Some("save"),
            false,
        );
        let head = page_head(
            "文件重命名",
            "扫描 → 编排规则链 → 预览校验 → 执行落盘，全程可撤销",
            [load.into_any_element(), save.into_any_element()],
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
            .child(self.toolbar(cx))
            .child(self.rules(cx))
            .child(self.preview(cx))
            .child(self.summary(cx))
            .into_any_element()
    }
}
