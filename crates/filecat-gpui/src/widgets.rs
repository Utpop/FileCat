//! 原生 GPUI 基础控件：按钮、徽章、摘要胶囊、复选框、图标与输入框外观。
//!
//! 尺寸、配色与圆角逐项取自 `ui/base.py`，页面只组合这些控件，不各自发明样式。

use gpui::prelude::*;
use gpui::{
    AnyElement, Div, ElementId, FontWeight, SharedString, Stateful, Svg, div, px, rgb, svg,
};

use crate::theme::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    Normal,
    Primary,
    Cta,
    Sm,
    SmSoft,
    SmBrand,
    Mid,
}

pub fn icon(name: &'static str, color: u32, size: f32) -> Svg {
    svg()
        .path(SharedString::from(format!("icons/{name}.svg")))
        .size(px(size))
        .flex_none()
        .text_color(rgb(color))
}

/// 普通 GPUI 文本：沿用 Python 版“小字号一律 Regular、≥16 才加粗”的中文字重策略。
pub fn text(value: impl Into<SharedString>, size: f32, color: u32, bold: bool) -> Div {
    let mut d = div()
        .font_family(FONT)
        .text_size(px(size))
        .line_height(px((size * 1.35).ceil()))
        .text_color(rgb(color))
        .whitespace_nowrap()
        .child(value.into());
    if bold {
        d = d.font_weight(FontWeight::BOLD);
    }
    d
}

/// 普通按钮。返回的 `Div` 已带唯一 `id`，调用方直接链 `.on_click(...)`。
pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    kind: ButtonKind,
    icon_name: Option<&'static str>,
    disabled: bool,
) -> Stateful<Div> {
    let (height, font, radius, px_l, px_r) = match kind {
        ButtonKind::Normal | ButtonKind::Primary | ButtonKind::Cta => (34.0, 14.0, 6.0, 12.0, 12.0),
        ButtonKind::Sm | ButtonKind::SmBrand | ButtonKind::SmSoft => (26.0, 12.0, 5.0, 9.0, 9.0),
        ButtonKind::Mid => (30.0, 12.0, 5.0, 10.0, 10.0),
    };
    let radius = if kind == ButtonKind::Cta { 8.0 } else { radius };
    let (bg, border, fg, border_w) = if disabled {
        match kind {
            ButtonKind::Cta => (BRAND_OFF, BRAND_OFF, WHITE, 1.0),
            ButtonKind::Primary => (S2, S2, T4, 1.0),
            ButtonKind::SmSoft => (S2, S2, T3, 0.0),
            _ => (WHITE, LINE, T4, 1.0),
        }
    } else {
        match kind {
            ButtonKind::Normal => (WHITE, LINE, T1, 1.0),
            ButtonKind::Primary => (T1, T1, WHITE, 1.0),
            ButtonKind::Cta => (BRAND, BRAND, WHITE, 1.0),
            ButtonKind::Sm => (WHITE, LINE, T1, 1.0),
            ButtonKind::SmSoft => (S2, S2, T1, 0.0),
            ButtonKind::SmBrand => (WHITE, BRAND_OFF, BRAND, 1.0),
            ButtonKind::Mid => (WHITE, LINE, T1, 1.0),
        }
    };
    let hover_bg = match kind {
        ButtonKind::Cta => BRAND_HI,
        ButtonKind::Primary => 0x2A2A2A,
        ButtonKind::SmSoft => SEL,
        _ => S1,
    };
    let mut d = div()
        .id(id)
        .h(px(height))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .pl(px(px_l))
        .pr(px(px_r))
        .rounded(px(radius))
        .bg(rgb(bg))
        .text_color(rgb(fg));
    if border_w > 0.0 {
        d = d.border(px(border_w)).border_color(rgb(border));
    }
    if !disabled {
        d = d
            .cursor_pointer()
            .hover(move |style| style.bg(rgb(hover_bg)));
    }
    if let Some(name) = icon_name {
        d = d.child(icon(name, fg, 14.0));
    }
    d.child(
        div()
            .font_family(FONT)
            .text_size(px(font))
            .line_height(px((font * 1.25).ceil()))
            .child(label.into()),
    )
}

pub fn badge(label: impl Into<SharedString>, tone: Tone) -> Div {
    let (bg, fg) = tone.colors();
    div()
        .h(px(18.0))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .px(px(6.0))
        .rounded(px(R_XS))
        .bg(rgb(bg))
        .text_color(rgb(fg))
        .font_family(FONT)
        .text_size(px(11.0))
        .line_height(px(15.0))
        .whitespace_nowrap()
        .child(label.into())
}

/// 摘要胶囊：数字为 0 一律灰，只有真的有数才亮出对应语气。
pub fn chip(label: &'static str, value: impl ToString, tone: Tone) -> Div {
    let value = value.to_string();
    let busy = value
        .parse::<i64>()
        .map(|n| n != 0)
        .unwrap_or(!value.is_empty());
    let (bg, fg) = if busy {
        tone.colors()
    } else {
        Tone::Muted.colors()
    };
    let value_color = if busy { fg } else { T1 };
    div()
        .h(px(26.0))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.0))
        .px(px(8.0))
        .rounded(px(R_XS))
        .bg(rgb(bg))
        .child(
            div()
                .font_family(FONT)
                .text_size(px(11.0))
                .line_height(px(15.0))
                .text_color(rgb(fg))
                .whitespace_nowrap()
                .child(label),
        )
        .child(
            div()
                .font_family(FONT)
                .text_size(px(12.0))
                .line_height(px(16.0))
                .text_color(rgb(value_color))
                .whitespace_nowrap()
                .child(value),
        )
}

/// 14×14 自绘复选框（圆角 4）：选中黑底白勾，未选中白底灰边。
pub fn checkbox(checked: bool) -> Div {
    if checked {
        div()
            .size(px(14.0))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(px(R_XS))
            .bg(rgb(T1))
            .child(icon("check", WHITE, 11.0))
    } else {
        div()
            .size(px(14.0))
            .flex_none()
            .rounded(px(R_XS))
            .bg(rgb(WHITE))
            .border(px(1.0))
            .border_color(rgb(LINE2))
    }
}

/// 只读下拉外观（点击由调用方挂到返回的 `Div` 上）。
pub fn select_box(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    width: f32,
    height: f32,
) -> Stateful<Div> {
    let base = div()
        .id(id)
        .h(px(height))
        .flex()
        .items_center()
        .gap(px(8.0))
        .pl(px(10.0))
        .pr(px(8.0))
        .rounded(px(R_CARD))
        .border(px(1.0))
        .border_color(rgb(LINE))
        .bg(rgb(WHITE))
        .cursor_pointer()
        .hover(|style| style.bg(rgb(S1)))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .font_family(FONT)
                .text_size(px(12.0))
                .line_height(px(16.0))
                .text_color(rgb(T1))
                .whitespace_nowrap()
                .text_ellipsis()
                .child(label.into()),
        )
        .child(icon("down", T2, 13.0));
    if width > 0.0 {
        base.w(px(width)).flex_none()
    } else {
        base.flex_1().min_w(px(0.0))
    }
}

/// 输入框外观：与 Python `Input` 令牌一致（36 高、4 圆角、可选前置图标）。
pub fn input_shell(
    width: Option<f32>,
    height: f32,
    icon_name: Option<&'static str>,
    value: impl Into<SharedString>,
    placeholder: bool,
) -> Div {
    let mut d = div()
        .h(px(height))
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(10.0))
        .rounded(px(5.0))
        .border(px(1.0))
        .border_color(rgb(LINE2))
        .bg(rgb(WHITE));
    if let Some(width) = width {
        d = d.w(px(width)).flex_none();
    } else {
        d = d.flex_1().min_w(px(0.0));
    }
    if let Some(name) = icon_name {
        d = d.child(icon(name, T3, 15.0));
    }
    d.child(
        div()
            .flex_1()
            .min_w(px(0.0))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .font_family(FONT)
            .text_size(px(13.0))
            .line_height(px(18.0))
            .text_color(rgb(if placeholder { T2 } else { T1 }))
            .child(value.into()),
    )
}

pub fn hline(color: u32) -> Div {
    div().h(px(1.0)).w_full().flex_none().bg(rgb(color))
}

/// 页头：左侧大标题（22px Bold）+ 副标题，右侧操作按钮。固定高 49，与 Python `PageHead` 一致。
pub fn page_head(
    title: &'static str,
    subtitle: &'static str,
    actions: impl IntoIterator<Item = AnyElement>,
) -> Div {
    div()
        .h(px(49.0))
        .flex_none()
        .flex()
        .items_start()
        .gap(px(16.0))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(text(title, 22.0, T1, true))
                .child(text(subtitle, 12.0, T2, false)),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.0))
                .pt(px(2.0))
                .children(actions),
        )
}

/// 空状态：淡色 40px 图标 + 标题 + 一行提示，整体在可用高度里垂直居中。
pub fn empty_state(icon_name: &'static str, title: &'static str, hint: &'static str) -> Div {
    div()
        .flex_1()
        .min_h(px(0.0))
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(4.0))
        .child(div().mb(px(6.0)).child(icon(icon_name, 0xC4C4C4, 40.0)))
        .child(text(title, 15.0, T1, false))
        .child(text(hint, 12.0, T3, false))
}
