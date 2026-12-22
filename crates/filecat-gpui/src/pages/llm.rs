//! 供应商配置页（纯 Rust GPUI）：直接读取 `namecat-core` 的供应商配置与整理要求文件。

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Entity, ScrollHandle, SharedString, Window, div, px, rgb};

use namecat_core::llm;
use namecat_core::provider::{self, Config};

use crate::app::FileCatApp;
use crate::backend;
use crate::dropdown::DropdownItem;
use crate::input::TextInput;
use crate::theme::*;
use crate::widgets::*;

pub fn join_instruction_lines(lines: &[String]) -> String {
    lines.join("\n")
}

/// 标题未保存提示：配置与整理要求任一有未保存改动都为真。
pub fn has_unsaved_changes(config_dirty: bool, instruction_dirty: bool) -> bool {
    config_dirty || instruction_dirty
}

/// 整理要求按行拆成可见可编辑的单行输入；增删行后保存时用 `\n` 拼回。
fn build_instruction_lines(cx: &mut Context<FileCatApp>, text: &str) -> Vec<Entity<TextInput>> {
    let mut lines = Vec::new();
    for line in text.split('\n') {
        let input = cx.new(|cx| {
            TextInput::new(
                cx,
                line.to_string(),
                "整理要求（可留空行）",
                0.0,
                28.0,
                12.0,
            )
            .flexible_framed()
        });
        cx.observe(&input, |this: &mut FileCatApp, _, cx| {
            this.llm.instruction_dirty = true;
            this.llm.last_test = None;
            cx.notify();
        })
        .detach();
        lines.push(input);
    }
    if lines.is_empty() {
        let input = cx.new(|cx| {
            TextInput::new(cx, "", "整理要求（可留空行）", 0.0, 28.0, 12.0).flexible_framed()
        });
        cx.observe(&input, |this: &mut FileCatApp, _, cx| {
            this.llm.instruction_dirty = true;
            this.llm.last_test = None;
            cx.notify();
        })
        .detach();
        lines.push(input);
    }
    lines
}

fn make_header_line(cx: &mut Context<FileCatApp>, text: String) -> Entity<TextInput> {
    let input =
        cx.new(|cx| TextInput::new(cx, text, "例如 X-Trace-Id: namecat", 300.0, 28.0, 12.0));
    cx.observe(&input, |this: &mut FileCatApp, _, cx| {
        this.llm.mark_config_changed();
        cx.notify();
    })
    .detach();
    input
}

fn build_header_lines(
    cx: &mut Context<FileCatApp>,
    headers: &[(String, String)],
) -> Vec<Entity<TextInput>> {
    if headers.is_empty() {
        return vec![make_header_line(cx, String::new())];
    }
    headers
        .iter()
        .map(|(key, value)| make_header_line(cx, format!("{key}: {value}")))
        .collect()
}

/// 请求头逐行解析：每行独立，因此值内分号/冒号都可保留。
pub fn parse_header_lines(lines: &[String]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for raw in lines {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = line.split_once(':') {
            let key = key.trim();
            if !key.is_empty() {
                out.push((key.to_string(), value.trim().to_string()));
            }
        }
    }
    out
}

pub struct LlmPage {
    pub cfg: Config,
    pub instruction: String,
    pub instruction_lines: Vec<Entity<TextInput>>,
    pub instruction_path: String,
    pub config_path: String,
    pub secret_saved: bool,
    pub config_saved: bool,
    pub notice_visible: bool,
    pub dirty: bool,
    /// 整理要求与供应商配置是两份独立落盘文件，保存其中一份不能清掉另一份的未保存提示。
    pub instruction_dirty: bool,
    /// 程序性回填输入框时，忽略接下来的 N 次输入观察者通知（不清测连结论）。
    pub suppress_dirty_notifications: u8,
    pub name_input: Entity<TextInput>,
    pub base_url_input: Entity<TextInput>,
    pub models_url_input: Entity<TextInput>,
    pub manual_model_input: Entity<TextInput>,
    pub api_key_input: Entity<TextInput>,
    pub header_lines: Vec<Entity<TextInput>>,
    pub last_test: Option<(bool, String)>,
    pub probing: bool,
    pub fetching: bool,
    pub probe_generation: u64,
    pub fetch_generation: u64,
    pub probe_cancel: Arc<AtomicBool>,
    pub fetch_cancel: Arc<AtomicBool>,
    pub instruction_scroll: ScrollHandle,
    pub headers_scroll: ScrollHandle,
    pub left_scroll: ScrollHandle,
}

impl LlmPage {
    pub fn new(cx: &mut Context<FileCatApp>) -> Self {
        let config_path = backend::data_root()
            .join(provider::CONFIG_NAME)
            .to_string_lossy()
            .into_owned();
        let secret_path = backend::data_root()
            .join(namecat_core::secrets::SECRET_FILE)
            .to_string_lossy()
            .into_owned();
        let instruction_path = backend::data_root().join(llm::INSTRUCTION_NAME);
        let instruction_path_str = instruction_path.to_string_lossy().into_owned();
        let cfg = provider::effective_provider_config(&config_path, &secret_path);
        let config_saved = PathBuf::from(&config_path).is_file();
        // 状态以磁盘上真实可解密的凭据为准；环境变量兜底出来的 key 不能谎称已保存。
        let secret_saved = namecat_core::secrets::has_secret(&secret_path);
        let instruction = llm::read_instruction(&instruction_path_str);
        let name_input = cx.new(|cx| {
            TextInput::new(
                cx,
                cfg.name.clone(),
                "例如 OpenAI Compatible",
                260.0,
                30.0,
                12.0,
            )
        });
        let base_url_input = cx.new(|cx| {
            TextInput::new(
                cx,
                cfg.base_url.clone(),
                "https://api.openai.com/v1",
                300.0,
                30.0,
                12.0,
            )
        });
        let models_url_input = cx.new(|cx| {
            TextInput::new(
                cx,
                cfg.models_url.clone(),
                "留空 = 按基础 URL 自动推算",
                300.0,
                30.0,
                12.0,
            )
        });
        let manual_model_input =
            cx.new(|cx| TextInput::new(cx, "", "手动输入模型名", 200.0, 30.0, 12.0));
        let api_key_input = cx.new(|cx| {
            TextInput::new(cx, "", "粘贴你的密钥（留空沿用已保存）", 300.0, 30.0, 12.0).masked()
        });
        let header_lines = build_header_lines(cx, &cfg.headers);
        let instruction_lines = build_instruction_lines(cx, &instruction);
        Self {
            cfg,
            instruction,
            instruction_lines,
            instruction_path: instruction_path_str,
            config_path,
            secret_saved,
            config_saved,
            notice_visible: true,
            dirty: false,
            instruction_dirty: false,
            suppress_dirty_notifications: 0,
            name_input,
            base_url_input,
            models_url_input,
            manual_model_input,
            api_key_input,
            header_lines,
            last_test: None,
            probing: false,
            fetching: false,
            probe_generation: 0,
            fetch_generation: 0,
            probe_cancel: Arc::new(AtomicBool::new(false)),
            fetch_cancel: Arc::new(AtomicBool::new(false)),
            instruction_scroll: ScrollHandle::new(),
            headers_scroll: ScrollHandle::new(),
            left_scroll: ScrollHandle::new(),
        }
    }

    /// 把可编辑输入框的当前文本同步进生效明细（只更新内存，不落盘）。
    pub fn instruction_text(&self, cx: &App) -> String {
        let lines: Vec<String> = self
            .instruction_lines
            .iter()
            .map(|line| line.read(cx).text())
            .collect();
        join_instruction_lines(&lines)
    }

    /// 把可编辑输入框的当前文本同步进生效明细（只更新内存，不落盘）。
    pub fn sync_from_inputs(&mut self, cx: &App) {
        let name = self.name_input.read(cx).text();
        let base_url = self.base_url_input.read(cx).text();
        let models_url = self.models_url_input.read(cx).text();
        self.cfg.name = if name.trim().is_empty() {
            "OpenAI Compatible".into()
        } else {
            name.trim().to_string()
        };
        self.cfg.base_url = base_url.trim().to_string();
        self.cfg.models_url = models_url.trim().to_string();
        let lines: Vec<String> = self
            .header_lines
            .iter()
            .map(|line| line.read(cx).text())
            .collect();
        self.cfg.headers = parse_header_lines(&lines);
    }

    /// 任一影响联网请求的配置发生改动：标脏、清旧测连结论，并立刻作废/取消
    /// 所有在途测连与拉模型。任何输入框、动态请求头、下拉、手动模型入口都必须
    /// 走这里，不能只在请求启动处比较 generation。
    pub fn mark_config_changed(&mut self) {
        self.dirty = true;
        self.last_test = None;
        if self.probing {
            self.probe_cancel.store(true, Ordering::Relaxed);
            self.probe_generation = self.probe_generation.wrapping_add(1);
            self.probing = false;
        }
        if self.fetching {
            self.fetch_cancel.store(true, Ordering::Relaxed);
            self.fetch_generation = self.fetch_generation.wrapping_add(1);
            self.fetching = false;
        }
    }

    /// 从磁盘重新加载配置与整理要求；返回是否作废了仍在途的测连/拉模型等待。
    pub fn reload(&mut self, cx: &mut Context<FileCatApp>) -> bool {
        let had_inflight = self.probing || self.fetching;
        // 重新进入页面即从磁盘重读：作废任何仍在途的测连/拉模型结果，避免迟到回写。
        self.probe_cancel.store(true, Ordering::Relaxed);
        self.fetch_cancel.store(true, Ordering::Relaxed);
        self.probe_generation = self.probe_generation.wrapping_add(1);
        self.fetch_generation = self.fetch_generation.wrapping_add(1);
        self.probing = false;
        self.fetching = false;
        let secret_path = backend::data_root()
            .join(namecat_core::secrets::SECRET_FILE)
            .to_string_lossy()
            .into_owned();
        self.cfg = provider::effective_provider_config(&self.config_path, &secret_path);
        self.config_saved = PathBuf::from(&self.config_path).is_file();
        self.secret_saved = namecat_core::secrets::has_secret(&secret_path);
        self.dirty = false;
        self.instruction_dirty = false;
        self.last_test = None;
        // 回填名称/基础URL/模型列表URL/手动模型/API Key 五个输入；程序性通知不标脏。
        self.suppress_dirty_notifications = 5;
        let name = self.cfg.name.clone();
        let base_url = self.cfg.base_url.clone();
        let models_url = self.cfg.models_url.clone();
        self.name_input
            .update(cx, |input, cx| input.set_text(name, cx));
        self.base_url_input
            .update(cx, |input, cx| input.set_text(base_url, cx));
        self.models_url_input
            .update(cx, |input, cx| input.set_text(models_url, cx));
        self.manual_model_input
            .update(cx, |input, cx| input.set_text("", cx));
        self.api_key_input
            .update(cx, |input, cx| input.set_text("", cx));
        self.instruction = llm::read_instruction(&self.instruction_path);
        self.instruction_lines = build_instruction_lines(cx, &self.instruction);
        self.header_lines = build_header_lines(cx, &self.cfg.headers);
        had_inflight
    }

    fn row(title: &'static str, desc: &'static str, control: AnyElement) -> AnyElement {
        div()
            .h(px(52.0))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(text(title, 16.0, T1, false))
                    .child(text(desc, 12.0, T3, false)),
            )
            .child(control)
            .into_any_element()
    }

    fn section(title: &'static str, card: gpui::Div) -> AnyElement {
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(text(title, 16.0, T1, false))
            .child(card)
            .into_any_element()
    }

    fn card(children: impl IntoIterator<Item = AnyElement>) -> gpui::Div {
        div()
            .flex()
            .flex_col()
            .p(px(16.0))
            .bg(rgb(WHITE))
            .border(px(1.0))
            .border_color(rgb(LINE))
            .rounded(px(R_CARD))
            .children(children)
    }

    fn state_card(&self) -> AnyElement {
        let protocol = provider::protocol_text(&self.cfg.protocol).unwrap_or(&self.cfg.protocol);
        let base_url = if self.cfg.base_url.trim().is_empty() {
            "未填写"
        } else {
            &self.cfg.base_url
        };
        let key = if self.secret_saved {
            "已保存（不回显）"
        } else {
            "未填写"
        };
        let model = if self.cfg.model.trim().is_empty() {
            "未选择"
        } else {
            &self.cfg.model
        };
        let models = format!("{} 个", self.cfg.models.len());
        let source = if self.config_saved {
            "本机配置"
        } else {
            "环境变量（还没保存过本机配置）"
        };
        let rows = [
            ("供应商", self.cfg.name.clone()),
            ("协议", protocol.to_string()),
            ("基础 URL", base_url.to_string()),
            ("API Key", key.to_string()),
            ("模型", model.to_string()),
            ("模型列表", models),
            ("配置来源", source.to_string()),
        ];
        let badge_el = if self.probing {
            badge("测试中…", Tone::Info).into_any_element()
        } else {
            match &self.last_test {
                Some((true, _)) => badge("已连接", Tone::Ok).into_any_element(),
                Some((false, _)) => badge("连接失败", Tone::Err).into_any_element(),
                None => badge("未就绪", Tone::Muted).into_any_element(),
            }
        };
        let mut col = div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .p(px(16.0))
            .bg(rgb(WHITE))
            .border(px(1.0))
            .border_color(rgb(LINE))
            .rounded(px(R_CARD))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(text("当前生效", 16.0, T1, false))
                    .child(div().flex_1())
                    .child(badge_el),
            );
        for (k, v) in rows {
            col = col.child(
                div()
                    .h(px(26.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .w(px(76.0))
                            .flex_none()
                            .child(text(k, 12.0, T2, false)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .font_family(FONT)
                            .text_size(px(12.0))
                            .text_color(rgb(T1))
                            .child(v),
                    ),
            );
        }
        col.child(text(
            "改完要点「保存配置」；密钥不会写进预设与日志",
            12.0,
            T3,
            false,
        ))
        .into_any_element()
    }

    fn require_card(&self, cx: &mut Context<FileCatApp>) -> AnyElement {
        let lines = self.instruction_lines.len();
        let editor_body = div()
            .id("llm-instruction")
            .flex_1()
            .min_h(px(0.0))
            .overflow_y_scroll()
            .track_scroll(&self.instruction_scroll)
            .p(px(8.0))
            .pr(px(10.0))
            .rounded(px(R_XS))
            .border(px(1.0))
            .border_color(rgb(LINE))
            .bg(rgb(S1))
            .flex()
            .flex_col()
            .gap(px(5.0))
            .children(self.instruction_lines.iter().enumerate().map(|(i, line)| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(line.clone())
                    .child(
                        div()
                            .id(SharedString::from(format!("llm-req-del-{i}")))
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.6))
                            .on_click(cx.listener(
                                move |this: &mut FileCatApp,
                                      _: &gpui::ClickEvent,
                                      _window: &mut Window,
                                      cx| {
                                    if this.llm.instruction_lines.len() > 1 {
                                        this.llm.instruction_lines.remove(i);
                                        this.llm.instruction_dirty = true;
                                        this.llm.last_test = None;
                                        this.status = "已删除整理要求一行（未保存）".into();
                                        cx.notify();
                                    }
                                },
                            ))
                            .child(icon("trash", T3, 13.0)),
                    )
            }));
        let editor = div()
            .relative()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .child(editor_body)
            .child(crate::scrollbar::vertical(&self.instruction_scroll));
        div()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(14.0))
            .bg(rgb(WHITE))
            .border(px(1.0))
            .border_color(rgb(LINE))
            .rounded(px(R_CARD))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(text("整理要求", 16.0, T1, false))
                    .child(div().flex_1())
                    .child(text(format!("{lines} 行"), 12.0, T3, false)),
            )
            .child(
                div()
                    .h(px(30.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(icon("file", T2, 14.0))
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
                            .child(self.instruction_path.clone()),
                    )
                    .child(
                        button(
                            "llm-edit-req-external",
                            "在记事本中编辑…",
                            ButtonKind::Sm,
                            None,
                            false,
                        )
                        .on_click(cx.listener(
                            |this: &mut FileCatApp,
                             _: &gpui::ClickEvent,
                             _window: &mut Window,
                             cx| {
                                let path = this.llm.instruction_path.clone();
                                match llm::ensure_instruction_file(&path) {
                                    Ok(_) => match std::process::Command::new("notepad")
                                        .arg(&path)
                                        .spawn()
                                    {
                                        Ok(_) => {
                                            this.status =
                                                "已在记事本打开整理要求；保存后点「重新加载」"
                                                    .into();
                                        }
                                        Err(err) => {
                                            this.status = format!("无法启动记事本：{err}").into()
                                        }
                                    },
                                    Err(err) => {
                                        this.status = format!("准备整理要求文件失败：{err}").into()
                                    }
                                }
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        button("llm-reload-req", "重新加载", ButtonKind::Sm, None, false).on_click(
                            cx.listener(
                                |this: &mut FileCatApp,
                                 _: &gpui::ClickEvent,
                                 _window: &mut Window,
                                 cx| {
                                    let text = llm::read_instruction(&this.llm.instruction_path);
                                    let lines = build_instruction_lines(cx, &text);
                                    this.llm.instruction = text;
                                    this.llm.instruction_lines = lines;
                                    this.llm.instruction_dirty = false;
                                    this.status = "已重新加载整理要求".into();
                                    cx.notify();
                                },
                            ),
                        ),
                    ),
            )
            .child(editor)
            .child(
                button(
                    "llm-req-add-line",
                    "加一行",
                    ButtonKind::Sm,
                    Some("plus"),
                    false,
                )
                .on_click(cx.listener(
                    |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                        let mut fresh = build_instruction_lines(cx, "");
                        if let Some(input) = fresh.pop() {
                            this.llm.instruction_lines.push(input);
                        }
                        this.llm.instruction_dirty = true;
                        this.llm.last_test = None;
                        this.status = "已添加整理要求一行（未保存）".into();
                        cx.notify();
                    },
                )),
            )
            .child(div().h(px(6.0)))
            .child(
                div()
                    .h(px(30.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        button("llm-reset-req", "恢复默认", ButtonKind::Sm, None, false).on_click(
                            cx.listener(
                                |this: &mut FileCatApp,
                                 _: &gpui::ClickEvent,
                                 _window: &mut Window,
                                 cx| {
                                    match llm::write_instruction(
                                        &this.llm.instruction_path,
                                        llm::DEFAULT_INSTRUCTION,
                                        true,
                                    ) {
                                        Ok(_) => {
                                            let text =
                                                llm::read_instruction(&this.llm.instruction_path);
                                            let lines = build_instruction_lines(cx, &text);
                                            this.llm.instruction = text;
                                            this.llm.instruction_lines = lines;
                                            this.llm.instruction_dirty = false;
                                            this.status = "已恢复默认整理要求".into();
                                        }
                                        Err(err) => {
                                            this.status = format!("恢复默认失败：{err}").into()
                                        }
                                    }
                                    cx.notify();
                                },
                            ),
                        ),
                    )
                    .child(div().flex_1())
                    .child(
                        button("llm-save-req", "保存要求", ButtonKind::Mid, None, false).on_click(
                            cx.listener(
                                |this: &mut FileCatApp,
                                 _: &gpui::ClickEvent,
                                 _window: &mut Window,
                                 cx| {
                                    let content = this.llm.instruction_text(cx);
                                    match llm::write_instruction(
                                        &this.llm.instruction_path,
                                        &content,
                                        true,
                                    ) {
                                        Ok(_) => {
                                            this.llm.instruction = content;
                                            this.llm.instruction_dirty = false;
                                            this.status = "已保存整理要求".into();
                                        }
                                        Err(err) => {
                                            this.status = format!("保存整理要求失败：{err}").into()
                                        }
                                    }
                                    cx.notify();
                                },
                            ),
                        ),
                    ),
            )
            .into_any_element()
    }

    pub fn render(&self, cx: &mut Context<FileCatApp>) -> AnyElement {
        let dirty_label = div()
            .h(px(34.0))
            .w(px(80.0))
            .flex()
            .items_center()
            .justify_end()
            .child(text(
                if has_unsaved_changes(self.dirty, self.instruction_dirty) {
                    "有未保存的修改"
                } else {
                    "与磁盘一致"
                },
                11.0,
                if has_unsaved_changes(self.dirty, self.instruction_dirty) {
                    WARN
                } else {
                    T3
                },
                false,
            ));
        let actions = [
            dirty_label.into_any_element(),
            button(
                "llm-open-dir",
                "打开配置目录",
                ButtonKind::Normal,
                Some("open"),
                false,
            )
            .on_click(cx.listener(
                |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, _cx| {
                    let dir = crate::backend::data_root();
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = std::process::Command::new("explorer").arg(&dir).spawn();
                    this.status = "已打开配置目录".into();
                },
            ))
            .into_any_element(),
            button("llm-save", "保存配置", ButtonKind::Primary, None, false)
                .on_click(cx.listener(
                    |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                        this.llm.sync_from_inputs(cx);
                        let entered = this.llm.api_key_input.read(cx).text().trim().to_string();
                        if !entered.is_empty() {
                            this.llm.cfg.api_key = entered.clone();
                        }
                        let secret_path = crate::backend::data_root()
                            .join(namecat_core::secrets::SECRET_FILE)
                            .to_string_lossy()
                            .into_owned();
                        let key_arg = if entered.is_empty() {
                            None
                        } else {
                            Some(entered.as_str())
                        };
                        match provider::save_config(
                            &this.llm.cfg,
                            &this.llm.config_path,
                            key_arg,
                            &secret_path,
                        ) {
                            Ok(saved) => {
                                this.llm.config_saved = true;
                                this.llm.secret_saved =
                                    namecat_core::secrets::has_secret(&secret_path);
                                // 清空密钥输入框是程序性回填，不应被输入观察者误判为用户新编辑。
                                this.llm.suppress_dirty_notifications = 1;
                                this.llm
                                    .api_key_input
                                    .update(cx, |input, cx| input.set_text("", cx));
                                this.llm.dirty = false;
                                this.status = format!("已保存供应商配置：{saved}").into();
                            }
                            Err(err) => {
                                // 保留输入内容和 dirty，让用户修正后重试；绝不显示已保存。
                                this.status = format!("保存配置失败：{err}").into();
                            }
                        }
                        cx.notify();
                    },
                ))
                .into_any_element(),
        ];
        let head = page_head(
            "供应商配置",
            "OpenAI 兼容接口为主：填好地址与密钥，工作台里的「智能精简」就能用",
            actions,
        );

        let notice: AnyElement = if self.notice_visible {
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
                        .font_family(FONT)
                        .text_size(px(12.0))
                        .text_color(rgb(INFO))
                        .child("密钥只保存在本机，不进预设、不进日志"),
                )
                .child(
                    div()
                        .id("llm-notice-x")
                        .cursor_pointer()
                        .on_click(cx.listener(
                            |this: &mut FileCatApp,
                             _: &gpui::ClickEvent,
                             _window: &mut Window,
                             cx| {
                                this.llm.notice_visible = false;
                                cx.notify();
                            },
                        ))
                        .child(icon("x", INFO, 13.0)),
                )
                .into_any_element()
        } else {
            div().into_any_element()
        };

        let protocol = provider::protocol_text(&self.cfg.protocol).unwrap_or(&self.cfg.protocol);
        let preset_title = provider::preset_by_key(&self.cfg.preset)
            .map(|p| p.label)
            .unwrap_or(if self.cfg.preset == "custom" {
                "自定义供应商"
            } else {
                "自定义供应商"
            });

        let protocol_probe = crate::dropdown::probe("llm-protocol");
        let preset_probe = crate::dropdown::probe("llm-preset");
        let model_probe = crate::dropdown::probe("llm-model");
        let provider_card = Self::card([
            Self::row(
                "供应商名称",
                "只是给这个配置起个名字，不影响连接",
                self.name_input.clone().into_any_element(),
            ),
            Self::row(
                "协议",
                "决定请求打到哪里、怎么组织请求体",
                div()
                    .relative()
                    .flex_none()
                    .child(
                        select_box("llm-protocol", protocol, 230.0, 30.0).on_click(
                            cx.listener(
                                |this: &mut FileCatApp,
                                 event: &gpui::ClickEvent,
                                 _window: &mut Window,
                                 cx| {
                                    let items = provider::PROTOCOLS
                                        .iter()
                                        .map(|(value, label)| {
                                            DropdownItem::new(*value, *label)
                                        })
                                        .collect();
                                    let p = event.position();
                                    let selected = this.llm.cfg.protocol.clone();
                                    this.dropdown.open_at(
                                        "llm-protocol",
                                        230.0,
                                        items,
                                        Some(selected),
                                        gpui::point(p.x - px(115.0), p.y + px(8.0)),
                                    );
                                    cx.notify();
                                },
                            ),
                        ),
                    )
                    .child(protocol_probe)
                    .into_any_element(),
            ),
            Self::row(
                "供应商预设",
                "套用常用协议、地址与模型，仍可手动修改",
                div()
                    .relative()
                    .flex_none()
                    .child(
                        select_box("llm-preset", preset_title, 230.0, 30.0).on_click(
                            cx.listener(
                                |this: &mut FileCatApp,
                                 event: &gpui::ClickEvent,
                                 _window: &mut Window,
                                 cx| {
                                    let items = provider::PROVIDER_PRESETS
                                        .iter()
                                        .map(|preset| {
                                            DropdownItem::new(preset.key, preset.label)
                                        })
                                        .collect();
                                    let p = event.position();
                                    let selected = this.llm.cfg.preset.clone();
                                    this.dropdown.open_at(
                                        "llm-preset",
                                        230.0,
                                        items,
                                        Some(selected),
                                        gpui::point(p.x - px(115.0), p.y + px(8.0)),
                                    );
                                    cx.notify();
                                },
                            ),
                        ),
                    )
                    .child(preset_probe)
                    .into_any_element(),
            ),
            Self::row(
                "基础 URL",
                "接口根地址；一般不带 /chat/completions",
                self.base_url_input.clone().into_any_element(),
            ),
            Self::row(
                "API Key",
                "保存在本地。留空会保留已保存的密钥。",
                self.api_key_input.clone().into_any_element(),
            ),
            Self::row(
                "测试连接",
                "真发一个请求，验证地址、密钥与模型是否可用",
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        button(
                            "llm-test",
                            "测试连接",
                            ButtonKind::Mid,
                            Some("check"),
                            false,
                        )
                        .w(px(124.0))
                        .on_click(cx.listener(
                            |this: &mut FileCatApp,
                             _: &gpui::ClickEvent,
                             _window: &mut Window,
                             cx| {
                                this.llm.sync_from_inputs(cx);
                                let entered =
                                    this.llm.api_key_input.read(cx).text().trim().to_string();
                                if !entered.is_empty() {
                                    this.llm.cfg.api_key = entered;
                                }
                                let cfg = this.llm.cfg.clone();
                                if this.llm.probing {
                                    return;
                                }
                                this.llm.probe_generation =
                                    this.llm.probe_generation.wrapping_add(1);
                                let generation = this.llm.probe_generation;
                                let cancel = Arc::new(AtomicBool::new(false));
                                this.llm.probe_cancel = cancel.clone();
                                this.llm.probing = true;
                                this.status = "正在后台测试连接…".into();
                                cx.notify();
                                cx.spawn(async move |this, cx| {
                                    let result = cx
                                        .background_executor()
                                        .spawn(async move {
                                            let guarded =
                                                crate::backend::llm_transport::CancellableTransport {
                                                    inner: crate::backend::llm_transport::UreqTransport,
                                                    cancel,
                                                };
                                            provider::test_connection(
                                                &cfg,
                                                &guarded,
                                            )
                                        })
                                        .await;
                                    let _ = this.update(cx, |this, cx| {
                                        if this.llm.probe_generation != generation {
                                            return;
                                        }
                                        this.llm.probing = false;
                                        this.llm.last_test =
                                            Some((result.ok, result.message.clone()));
                                        this.status =
                                            format!("测试连接：{}", result.message).into();
                                        cx.notify();
                                    });
                                })
                                .detach();
                            },
                        )),
                    )
                    .child(
                        button(
                            "llm-cancel-test",
                            "取消",
                            ButtonKind::Mid,
                            None,
                            !self.probing,
                        )
                        .w(px(124.0))
                        .on_click(cx.listener(
                            |this: &mut FileCatApp,
                             _: &gpui::ClickEvent,
                             _window: &mut Window,
                             cx| {
                                if this.llm.probing {
                                    this.llm.probe_cancel.store(true, Ordering::Relaxed);
                                    this.llm.probe_generation =
                                        this.llm.probe_generation.wrapping_add(1);
                                    this.llm.probing = false;
                                    this.status =
                                        "已取消等待测试结果（后台请求会在超时后自行结束）".into();
                                    cx.notify();
                                }
                            },
                        )),
                    )
                    .into_any_element(),
            ),
        ]);
        let model_title = if self.cfg.model.is_empty() {
            "（还没有模型）".to_string()
        } else {
            self.cfg.model.clone()
        };
        let add_box = div()
            .h(px(30.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(self.manual_model_input.clone())
            .child(
                button(
                    "llm-add-model",
                    "添加",
                    ButtonKind::SmBrand,
                    Some("plus"),
                    false,
                )
                .on_click(cx.listener(
                    |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                        let name = this
                            .llm
                            .manual_model_input
                            .read(cx)
                            .text()
                            .trim()
                            .to_string();
                        if name.is_empty() {
                            this.status = "请输入要添加的模型名".into();
                        } else {
                            if !this.llm.cfg.models.contains(&name) {
                                this.llm.cfg.models.push(name.clone());
                            }
                            this.llm.cfg.model = name.clone();
                            this.llm.mark_config_changed();
                            this.llm
                                .manual_model_input
                                .update(cx, |input, cx| input.set_text("", cx));
                            this.status = format!("已添加并选中模型：{name}").into();
                        }
                        cx.notify();
                    },
                )),
            );
        let model_card = Self::card([
            Self::row(
                "模型",
                "实际用来干活的模型名",
                div()
                    .relative()
                    .flex_none()
                    .child(
                        select_box("llm-model", model_title, 260.0, 30.0).on_click(
                            cx.listener(
                                |this: &mut FileCatApp,
                                 event: &gpui::ClickEvent,
                                 _window: &mut Window,
                                 cx| {
                                    let models = &this.llm.cfg.models;
                                    if models.is_empty() {
                                        return;
                                    }
                                    let items = models
                                        .iter()
                                        .map(|model| {
                                            DropdownItem::new(model.clone(), model.clone())
                                        })
                                        .collect();
                                    let p = event.position();
                                    let selected = this.llm.cfg.model.clone();
                                    this.dropdown.open_at(
                                        "llm-model",
                                        260.0,
                                        items,
                                        Some(selected),
                                        gpui::point(p.x - px(130.0), p.y + px(8.0)),
                                    );
                                    cx.notify();
                                },
                            ),
                        ),
                    )
                    .child(model_probe)
                    .into_any_element(),
            ),
            Self::row(
                "手动添加模型",
                "接口不提供模型列表时，自己把模型名加进来",
                add_box.into_any_element(),
            ),
            Self::row(
                "获取并保存模型列表",
                "从接口拉一份模型清单存到本地",
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        button(
                            "llm-fetch",
                            "获取模型列表",
                            ButtonKind::Mid,
                            Some("refresh"),
                            false,
                        )
                        .w(px(124.0))
                        .on_click(cx.listener(
                            |this: &mut FileCatApp,
                             _: &gpui::ClickEvent,
                             _window: &mut Window,
                             cx| {
                                this.llm.sync_from_inputs(cx);
                                let entered =
                                    this.llm.api_key_input.read(cx).text().trim().to_string();
                                if !entered.is_empty() {
                                    this.llm.cfg.api_key = entered;
                                }
                                let cfg = this.llm.cfg.clone();
                                if this.llm.fetching {
                                    return;
                                }
                                this.llm.fetch_generation =
                                    this.llm.fetch_generation.wrapping_add(1);
                                let generation = this.llm.fetch_generation;
                                let cancel = Arc::new(AtomicBool::new(false));
                                this.llm.fetch_cancel = cancel.clone();
                                this.llm.fetching = true;
                                this.status = "正在后台获取模型列表…".into();
                                cx.notify();
                                cx.spawn(async move |this, cx| {
                                    let (models, err) = cx
                                        .background_executor()
                                        .spawn(async move {
                                            let guarded =
                                                crate::backend::llm_transport::CancellableTransport {
                                                    inner: crate::backend::llm_transport::UreqTransport,
                                                    cancel,
                                                };
                                            provider::list_models(
                                                &cfg,
                                                &guarded,
                                            )
                                        })
                                        .await;
                                    let _ = this.update(cx, |this, cx| {
                                        if this.llm.fetch_generation != generation {
                                            return;
                                        }
                                        this.llm.fetching = false;
                                        if err.is_empty() {
                                            let count = models.len();
                                            this.llm.cfg.models = models;
                                            if this.llm.cfg.model.trim().is_empty() {
                                                if let Some(first) = this.llm.cfg.models.first() {
                                                    this.llm.cfg.model = first.clone();
                                                }
                                            }
                                            this.llm.dirty = true;
                                            this.llm.last_test = None;
                                            this.status = format!(
                                                "已获取 {count} 个模型（点「保存配置」落盘）"
                                            )
                                            .into();
                                        } else {
                                            this.status = format!("获取模型列表失败：{err}").into();
                                        }
                                        cx.notify();
                                    });
                                })
                                .detach();
                            },
                        )),
                    )
                    .child(
                        button(
                            "llm-cancel-fetch",
                            "取消",
                            ButtonKind::Mid,
                            None,
                            !self.fetching,
                        )
                        .w(px(124.0))
                        .on_click(cx.listener(
                            |this: &mut FileCatApp,
                             _: &gpui::ClickEvent,
                             _window: &mut Window,
                             cx| {
                                if this.llm.fetching {
                                    this.llm.fetch_cancel.store(true, Ordering::Relaxed);
                                    this.llm.fetch_generation =
                                        this.llm.fetch_generation.wrapping_add(1);
                                    this.llm.fetching = false;
                                    this.status =
                                        "已取消等待模型列表（后台请求会在超时后自行结束）".into();
                                    cx.notify();
                                }
                            },
                        )),
                    )
                    .into_any_element(),
            ),
        ]);
        let advanced_card = Self::card([
            Self::row(
                "模型列表 URL",
                "拉模型清单用的地址；留空按基础 URL 推算",
                self.models_url_input.clone().into_any_element(),
            ),
            div()
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(text("自定义请求头", 16.0, T1, false))
                .child(text(
                    "可选。每行一条 Key: Value，同名覆盖；值内分号/冒号均可保留，编辑后随保存/测连/拉模型生效",
                    12.0,
                    T3,
                    false,
                ))
                .child(
                    div()
                        .relative()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .id("llm-header-lines")
                                .max_h(px(180.0))
                                .overflow_y_scroll()
                                .track_scroll(&self.headers_scroll)
                                .flex()
                                .flex_col()
                                .gap(px(5.0))
                                .children(self.header_lines.iter().enumerate().map(|(i, line)| {
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(line.clone())
                                .child(
                                    div()
                                        .id(SharedString::from(format!("llm-header-del-{i}")))
                                        .cursor_pointer()
                                        .hover(|s| s.opacity(0.6))
                                        .on_click(cx.listener(
                                            move |this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                                                if this.llm.header_lines.len() > 1 {
                                                    this.llm.header_lines.remove(i);
                                                    this.llm.mark_config_changed();
                                                    this.status = "已删除一条请求头（未保存）".into();
                                                    cx.notify();
                                                }
                                            },
                                        ))
                                        .child(icon("trash", T3, 13.0)),
                                )
                                })),
                        )
                        .child(crate::scrollbar::vertical(&self.headers_scroll)),
                )
                .child(
                    button("llm-header-add", "加一条请求头", ButtonKind::Sm, Some("plus"), false).on_click(
                        cx.listener(|this: &mut FileCatApp, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                            let input = make_header_line(cx, String::new());
                            this.llm.header_lines.push(input);
                            this.llm.mark_config_changed();
                            this.status = "已添加一条请求头（未保存）".into();
                            cx.notify();
                        }),
                    ),
                )
                .into_any_element(),
        ]);
        let left_body = div()
            .id("llm-left")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.left_scroll)
            .pr(px(12.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(Self::section("供应商", provider_card))
            .child(Self::section("供应商模型", model_card))
            .child(Self::section("高级", advanced_card));
        let left = div()
            .relative()
            .flex_1()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .child(left_body)
            .child(crate::scrollbar::vertical(&self.left_scroll));
        let right = div()
            .w(px(392.0))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(self.state_card())
            .child(self.require_card(cx));
        let grid = div()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .gap(px(12.0))
            .child(left)
            .child(right);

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
            .child(grid)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_headers_parse_lines_keep_semicolons_and_colons() {
        let lines: Vec<String> = [
            " X-Trace-Id : namecat ",
            "X-Url: https://example.test/a:b",
            "X-Note: a;b;c",
            "",
            "# comment",
            "broken",
            ": empty-key",
        ]
        .into_iter()
        .map(str::to_string)
        .collect();
        let parsed = parse_header_lines(&lines);
        assert_eq!(
            parsed,
            vec![
                ("X-Trace-Id".to_string(), "namecat".to_string()),
                ("X-Url".to_string(), "https://example.test/a:b".to_string()),
                ("X-Note".to_string(), "a;b;c".to_string()),
            ]
        );
        assert!(parse_header_lines(&[]).is_empty());
        assert!(parse_header_lines(&["".to_string(), "# only comment".to_string()]).is_empty());
    }

    #[test]
    fn instruction_lines_preserve_blank_lines_and_trailing_newline() {
        let text = "第一行\n\n第三行\n";
        let parts: Vec<String> = text.split('\n').map(str::to_string).collect();
        assert_eq!(parts.len(), 4);
        assert_eq!(join_instruction_lines(&parts), text);
        assert_eq!(join_instruction_lines(&["单行".to_string()]), "单行");
        assert_eq!(join_instruction_lines(&[]), "");
    }

    #[test]
    fn unsaved_indicator_tracks_config_and_instruction_files_independently() {
        use super::has_unsaved_changes;

        assert!(!has_unsaved_changes(false, false));
        // 保存整理要求只清 instruction_dirty；供应商配置仍未保存时标题仍须提示。
        assert!(has_unsaved_changes(true, false));
        // 保存供应商配置只清 dirty；整理要求仍有未保存改动时标题仍须提示。
        assert!(has_unsaved_changes(false, true));
        assert!(has_unsaved_changes(true, true));
    }
}
