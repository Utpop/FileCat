#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! FileCat 纯 Rust 桌面入口（GPUI）。
//!
//! 二进制只链接 Rust：`namecat-core`（重命名）、`namecat-extract-core`（提取）
//! 与 GPUI；不加载 Python、PySide6 或 PyO3 扩展。

mod app;
mod assets;
mod backend;
mod dropdown;
mod input;
mod pages;
mod scrollbar;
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
        // 后台回归：NO_ACTIVATE 创建时不请求焦点，HIDDEN 另外要求创建后不显示窗口。
        // 正常启动不设置这些只读环境变量时，窗口选项与激活行为保持不变。
        let background = std::env::var_os("FILECAT_GPUI_NO_ACTIVATE").is_some();
        let hidden = background && std::env::var_os("FILECAT_GPUI_HIDDEN").is_some();
        let bounds = Bounds::centered(None, size(px(WIN_W), px(WIN_H)), cx);
        let opened = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(MIN_W), px(MIN_H))),
                focus: !background,
                show: !hidden,
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some(format!("FileCat {}", namecat_core::APP_VER).into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |_window, cx| cx.new(|cx| FileCatApp::new(cx)),
        );
        opened.detach_and_log_err(cx);
        // 正常运行保持与 Python 版一致：启动即激活窗口。
        // 后台截图/回归钩子可设 FILECAT_GPUI_NO_ACTIVATE=1，只创建不抢前台。
        if !background {
            cx.activate(true);
        }
    });
}
