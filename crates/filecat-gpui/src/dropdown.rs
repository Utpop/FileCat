//! 通用下拉选择状态：记录每个控件的窗口坐标，弹出列表在 deferred 叠层绘制，
//! 点击选项一步写入，不再用点击轮换值。规则属性另有带字段语义的 workspace 实现。

use std::cell::RefCell;
use std::collections::HashMap;

use gpui::prelude::*;
use gpui::{Bounds, Pixels, Point, px};

thread_local! {
    /// GPUI 在 UI 线程同步渲染/处理输入；各下拉控件的最新窗口边界按 id 缓存。
    static BOUNDS: RefCell<HashMap<&'static str, Bounds<Pixels>>> = RefCell::new(HashMap::new());
}

#[derive(Clone, Debug)]
pub struct DropdownItem {
    pub label: String,
    pub value: String,
}

impl DropdownItem {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct OpenDropdown {
    pub id: &'static str,
    pub at: Point<Pixels>,
    pub width: f32,
    pub items: Vec<DropdownItem>,
    pub selected: Option<String>,
}

#[derive(Clone)]
pub struct DropdownState {
    pub open: Option<OpenDropdown>,
}

impl Default for DropdownState {
    fn default() -> Self {
        Self { open: None }
    }
}

impl DropdownState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn close(&mut self) {
        self.open = None;
    }

    pub fn open_at(
        &mut self,
        id: &'static str,
        width: f32,
        items: Vec<DropdownItem>,
        selected: Option<String>,
        fallback: Point<Pixels>,
    ) {
        let rect = BOUNDS.with(|bounds| bounds.borrow().get(id).copied());
        let at = rect
            .map(|r| gpui::point(r.left(), r.bottom() + px(4.0)))
            .unwrap_or(fallback);
        self.open = Some(OpenDropdown {
            id,
            at,
            width,
            items,
            selected,
        });
    }
}

/// 透明边界探针：叠在 select_box 上，只记录布局，不拦截点击。
pub fn probe(id: &'static str) -> gpui::Canvas<()> {
    gpui::canvas(
        move |rect, _, _| {
            BOUNDS.with(|bounds| {
                bounds.borrow_mut().insert(id, rect);
            });
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top(px(0.0))
    .left(px(0.0))
    .w_full()
    .h_full()
}
