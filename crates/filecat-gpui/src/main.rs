//! FileCat 纯 Rust 桌面入口（GPUI）。
//!
//! 二进制只链接 Rust：`namecat-core`（重命名）、`namecat-extract-core`（提取）
//! 与 GPUI；不加载 Python、PySide6 或 PyO3 扩展。

mod app;
mod assets;
mod backend;
mod input;
mod pages;
mod theme;
mod widgets;

use gpui::prelude::*;
use gpui::{App, Bounds, KeyBinding, WindowBounds, WindowOptions, px, size};
use gpui_platform::application;

use app::FileCatApp;
use assets::Assets;
use theme::{MIN_H, MIN_W, WIN_H, WIN_W};

fn main() {
    application().with_assets(Assets).run(|cx: &mut App| {
        cx.bind_keys([
            KeyBinding::new("backspace", input::Backspace, None),
            KeyBinding::new("delete", input::Delete, None),
            KeyBinding::new("left", input::Left, None),
            KeyBinding::new("right", input::Right, None),
            KeyBinding::new("shift-left", input::SelectLeft, None),
            KeyBinding::new("shift-right", input::SelectRight, None),
            KeyBinding::new("ctrl-a", input::SelectAll, None),
            KeyBinding::new("ctrl-v", input::Paste, None),
            KeyBinding::new("ctrl-c", input::Copy, None),
            KeyBinding::new("ctrl-x", input::Cut, None),
            KeyBinding::new("home", input::Home, None),
            KeyBinding::new("end", input::End, None),
            KeyBinding::new("enter", input::EnterSeparator, None),
        ]);
        let bounds = Bounds::centered(None, size(px(WIN_W), px(WIN_H)), cx);
        let opened = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(MIN_W), px(MIN_H))),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some(format!("FileCat {}", namecat_core::APP_VER).into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |_window, cx| cx.new(|cx| FileCatApp::new(cx)),
        );
        opened.detach_and_log_err(cx);
        cx.activate(true);
    });
}
