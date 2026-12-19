//! 文件重命名工作台（纯 Rust GPUI）：布局、令牌、文案与 Python `ui/pages/workspace.py` 对照。

use gpui::prelude::*;
use gpui::{AnyElement, Context, Entity, SharedString, Window, div, px, rgb};

use crate::app::FileCatApp;
use crate::backend::rename::scan_root;
use crate::input::TextInput;
use crate::theme::*;
use crate::widgets::*;
use namecat_core::scan::{self, ScanResult};

pub const ONLY_LABELS: [&str; 5] = [
    "所有文件类型",
    "仅文件夹",
    "仅图片",
    "仅视频",
    "图片 + 视频",
];

pub struct WorkspacePage {
    pub root: String,
    pub path_input: Entity<TextInput>,
    pub only_idx: usize,
    pub recursive: bool,
    pub include_hidden: bool,
    pub scanned: usize,
    pub sort_idx: usize,
    pub scan_result: Option<ScanResult>,
}

impl WorkspacePage {
    pub fn new(cx: &mut Context<FileCatApp>, root: String) -> Self {
        Self {
            path_input: cx
                .new(|cx| TextInput::new(cx, root.clone(), "选择要处理的文件夹…", 0.0, 36.0, 13.0)),
            root,
            only_idx: 0,
            recursive: true,
            include_hidden: false,
            scanned: 0,
            sort_idx: 8,
            scan_result: None,
        }
    }

    fn toolbar(&self, cx: &mut Context<FileCatApp>) -> AnyElement {
        let row1 = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .h(px(36.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(10.0))
                    .rounded(px(5.0))
                    .border(px(1.0))
                    .border_color(rgb(LINE2))
                    .bg(rgb(WHITE))
                    .child(icon("folder", T3, 15.0))
                    .child(self.path_input.clone()),
            )
            .child(
                button("ws-pick", "选择目录…", ButtonKind::Normal, None, false).on_click(
                    cx.listener(
                        |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                let root = dir.to_string_lossy().into_owned();
                                this.workspace.root = root.clone();
                                this.workspace.scan_result = None;
                                this.workspace.scanned = 0;
                                this.status_path = root.clone().into();
                                this.status = "已选择目录，等待扫描".into();
                                crate::backend::prefs::save_last_root(&root);
                                this.workspace.path_input.update(cx, |input, cx| {
                                    input.set_text(root.clone(), cx);
                                });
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
                            this.workspace.root =
                                this.workspace.path_input.read(cx).text().trim().to_string();
                            this.workspace.scan();
                            this.status = if this.workspace.root.trim().is_empty() {
                                "请先选择要处理的文件夹".into()
                            } else {
                                format!("已扫描 {} 项", this.workspace.scanned).into()
                            };
                            cx.notify();
                        },
                    ),
                ),
            );

        let only =
            select_box("ws-only", ONLY_LABELS[self.only_idx], 148.0, 32.0).on_click(cx.listener(
                |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                    this.workspace.only_idx = (this.workspace.only_idx + 1) % ONLY_LABELS.len();
                    this.workspace.scan_result = None;
                    this.workspace.scanned = 0;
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
                    this.workspace.scan_result = None;
                    this.workspace.scanned = 0;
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
                    this.workspace.scan_result = None;
                    this.workspace.scanned = 0;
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
        let modes = scan::sort_modes();
        let sort_label = modes
            .get(self.sort_idx)
            .map(|m| m.1)
            .unwrap_or("路径（先目录后名称）");
        let sort = select_box("ws-sort", sort_label, 200.0, 26.0).on_click(cx.listener(
            |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                this.workspace.sort_idx = (this.workspace.sort_idx + 1) % scan::sort_modes().len();
                if this.workspace.scan_result.is_some() {
                    this.workspace.scan();
                }
                cx.notify();
            },
        ));
        let has_rows = self
            .scan_result
            .as_ref()
            .is_some_and(|r| !r.items.is_empty());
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
                !has_rows,
            ))
            .child(button(
                "ws-none",
                "全不选",
                ButtonKind::SmSoft,
                Some("square"),
                !has_rows,
            ))
            .child(expand_btn);

        let zone: AnyElement = if has_rows {
            self.table(cx)
        } else {
            div()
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
            ))
            .into_any_element()
        };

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

    fn table(&self, _cx: &mut Context<FileCatApp>) -> AnyElement {
        let Some(result) = self.scan_result.as_ref() else {
            return div().into_any_element();
        };
        let kind_text = |kind: &str| -> &'static str {
            match kind {
                "dir" => "文件夹",
                "image" => "图片",
                "video" => "视频",
                "file" => "文件",
                _ => "文件",
            }
        };
        let headers = [
            "",
            "序号",
            "类型",
            "原名称",
            "新名称",
            "所在文件夹",
            "状态",
            "说明",
        ];
        let mut head = div()
            .h(px(30.0))
            .flex_none()
            .flex()
            .items_center()
            .rounded(px(R_XS))
            .bg(rgb(S1));
        for (i, title) in headers.iter().enumerate() {
            let cell = match i {
                0 => div().w(px(34.0)).flex_none(),
                1 => div().w(px(56.0)).flex_none(),
                2 => div().w(px(74.0)).flex_none(),
                5 => div().w(px(200.0)).flex_none(),
                6 => div().w(px(104.0)).flex_none(),
                _ => div().flex_1().min_w(px(0.0)),
            };
            head = head.child(
                cell.h_full()
                    .flex()
                    .items_center()
                    .px(px(8.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .font_family(FONT)
                    .text_size(px(12.0))
                    .text_color(rgb(T2))
                    .child(*title),
            );
        }
        let root = self.root.trim().trim_end_matches(['\\', '/']).to_string();
        let rows = div()
            .id("ws-rows")
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .overflow_y_scroll()
            .children(result.items.iter().enumerate().map(|(i, it)| {
                let folder = std::path::Path::new(&it.path)
                    .parent()
                    .and_then(|p| p.strip_prefix(std::path::Path::new(&root)).ok())
                    .map(|rel| {
                        let s = rel.to_string_lossy().replace('/', "\\");
                        if s.is_empty() { ".".to_string() } else { s }
                    })
                    .unwrap_or_else(|| {
                        std::path::Path::new(&it.path)
                            .parent()
                            .map(|p| p.to_string_lossy().replace('/', "\\"))
                            .unwrap_or_default()
                    });
                let cell = |txt: String, color: u32, width: Option<f32>, flex: bool| {
                    let mut c = div()
                        .h_full()
                        .flex()
                        .items_center()
                        .px(px(8.0))
                        .flex_none()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .font_family(FONT)
                        .text_size(px(12.0))
                        .text_color(rgb(color))
                        .child(txt);
                    if flex {
                        c = c.flex_1().min_w(px(0.0));
                    }
                    if let Some(w) = width {
                        c = c.w(px(w)).flex_none();
                    }
                    c
                };
                div()
                    .id(SharedString::from(format!("ws-row-{i}")))
                    .h(px(34.0))
                    .w_full()
                    .flex()
                    .items_center()
                    .border_b(px(1.0))
                    .border_color(rgb(0xF0F0F0))
                    .hover(|s| s.bg(rgb(S1)))
                    .child(
                        div()
                            .w(px(34.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(checkbox(true)),
                    )
                    .child(cell(format!("{:02}", i + 1), T2, Some(56.0), false))
                    .child(cell(kind_text(&it.kind).to_string(), T1, Some(74.0), false))
                    .child(cell(it.name.clone(), T1, None, true))
                    .child(cell("—".into(), T2, None, true))
                    .child(cell(folder, T2, Some(200.0), false))
                    .child(cell("已扫描".into(), T2, Some(104.0), false))
                    .child(cell("尚未应用规则".into(), T3, None, true))
            }));
        div()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .gap(px(0.0))
            .child(head)
            .child(hline(LINE))
            .child(rows)
            .into_any_element()
    }

    fn summary(&self, cx: &mut Context<FileCatApp>) -> AnyElement {
        let total = self.scan_result.as_ref().map(|r| r.total()).unwrap_or(0);
        let chips = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(chip("对象总数", total, Tone::Info))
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

    pub fn scan(&mut self) {
        let root = self.root.trim().to_string();
        if root.is_empty() {
            self.scan_result = None;
            self.scanned = 0;
            return;
        }
        let result = scan_root(
            &root,
            self.only_idx,
            self.recursive,
            self.include_hidden,
            self.sort_idx,
        );
        self.scanned = result.total();
        self.scan_result = Some(result);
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
