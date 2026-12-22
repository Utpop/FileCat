//! 可见的垂直滚动条指示器：GPUI 0.3 的 `overflow_y_scroll` 默认不画滚动条，
//! 这里用 `track_scroll` 句柄在同一帧读取真实滚动范围并绘制轨道与滑块。

use gpui::prelude::*;
use gpui::{Bounds, ListState, ScrollHandle, canvas, fill, point, px, rgba, size};

/// 放在 `relative()` 容器中、紧贴右侧；内容不足以滚动时不绘制。
pub fn vertical(handle: &ScrollHandle) -> gpui::Canvas<()> {
    let handle = handle.clone();
    canvas(
        |_bounds, _window, _cx| (),
        move |bounds, _, window, _cx| {
            let max = handle.max_offset().y;
            let viewport = handle.bounds().size.height;
            if max <= px(0.5) || viewport <= px(0.5) || bounds.size.height <= px(8.0) {
                return;
            }
            let track = Bounds::new(
                point(bounds.right() - px(7.0), bounds.top() + px(2.0)),
                size(px(5.0), bounds.size.height - px(4.0)),
            );
            window.paint_quad(fill(track, rgba(0x00000010)));
            let ratio = viewport / (viewport + max);
            let thumb_h = (track.size.height * ratio)
                .max(px(24.0))
                .min(track.size.height);
            let offset = (-handle.offset().y).clamp(px(0.0), max);
            let progress = (offset / max).clamp(0.0, 1.0);
            let thumb = Bounds::new(
                point(
                    track.left() + px(1.0),
                    track.top() + (track.size.height - thumb_h) * progress,
                ),
                size(px(3.0), thumb_h),
            );
            window.paint_quad(fill(thumb, rgba(0x5A647380)));
        },
    )
    .absolute()
    .top(px(0.0))
    .right(px(0.0))
    .h_full()
    .w(px(8.0))
}

/// 虚拟 `list` / `uniform_list` 使用的只读滚动指示器。
///
/// 虚拟列表的滚动偏移保存在 GPUI 的 `ListState` 中，不再生成可见范围外的全部
/// 行元素；这里读取同一份已测量 bounds 与最大偏移，保持原有轨道/滑块外观。
pub fn vertical_virtual(state: &ListState) -> gpui::Canvas<()> {
    let state = state.clone();
    canvas(
        |_bounds, _window, _cx| (),
        move |bounds, _, window, _cx| {
            let viewport = state.viewport_bounds().size.height;
            let max = state.max_offset_for_scrollbar().y;
            if max <= px(0.5) || viewport <= px(0.5) || bounds.size.height <= px(8.0) {
                return;
            }
            let track = Bounds::new(
                point(bounds.right() - px(7.0), bounds.top() + px(2.0)),
                size(px(5.0), bounds.size.height - px(4.0)),
            );
            window.paint_quad(fill(track, rgba(0x00000010)));
            let ratio = viewport / (viewport + max);
            let thumb_h = (track.size.height * ratio)
                .max(px(24.0))
                .min(track.size.height);
            let offset = (-state.scroll_px_offset_for_scrollbar().y).clamp(px(0.0), max);
            let progress = (offset / max).clamp(0.0, 1.0);
            let thumb = Bounds::new(
                point(
                    track.left() + px(1.0),
                    track.top() + (track.size.height - thumb_h) * progress,
                ),
                size(px(3.0), thumb_h),
            );
            window.paint_quad(fill(thumb, rgba(0x5A647380)));
        },
    )
    .absolute()
    .top(px(0.0))
    .right(px(0.0))
    .h_full()
    .w(px(8.0))
}
