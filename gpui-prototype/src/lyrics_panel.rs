//! The lyrics at the right of the window: every line in bold, the current one larger and
//! bright, placed at `FOCUS` of the panel's height, fading out at the top and the bottom
//! (`src/lyrics.rs` with the `PANEL` style).

use gpui::{
    AnyElement, Context, ElementId, FontWeight, IntoElement, ParentElement, ScrollHandle, Styled,
    Window, div, linear_color_stop, linear_gradient, point, prelude::*, px,
};

use crate::shell::Encore;
use crate::theme;

const CURRENT_SIZE: f32 = 26.0;
const OTHER_SIZE: f32 = 22.0;
const LINE_GAP: f32 = 20.0;
/// Where the current line sits, as a share of the panel's height.
const FOCUS: f32 = 0.18;
const FADE_HEIGHT: f32 = 90.0;

pub fn view(encore: &Encore, window: &mut Window, cx: &mut Context<Encore>) -> AnyElement {
    let current = encore.current_line();
    keep_in_focus(&encore.lyrics_scroll, current, window, cx);

    let height = encore.lyrics_scroll.bounds().size.height.max(px(1.0));
    // Room above the first line and below the last, so any line can reach the focus.
    let mut list = div()
        .id("lyrics")
        .flex()
        .flex_col()
        .size_full()
        .px(px(16.0))
        .overflow_y_scroll()
        .track_scroll(&encore.lyrics_scroll)
        .child(div().flex_none().h(height));
    for (index, line) in encore.lyrics.iter().enumerate() {
        let is_current = Some(index) == current;
        list = list.child(
            div()
                .id(ElementId::Integer(index as u64))
                .flex_none()
                .px(px(10.0))
                .py(px(LINE_GAP))
                .rounded(px(10.0))
                .hover(|style| style.bg(theme::tint(0.05)))
                .text_size(px(if is_current { CURRENT_SIZE } else { OTHER_SIZE }))
                .font_weight(FontWeight::BOLD)
                .text_color(if is_current {
                    theme::fade(theme::text(), 1.0)
                } else {
                    theme::fade(theme::text(), 0.3)
                })
                .child(line.text.clone()),
        );
    }
    list = list.child(div().flex_none().h(height));

    let background = theme::lyrics();
    let edge = |angle: f32| {
        div().h(px(FADE_HEIGHT)).w_full().bg(linear_gradient(
            angle,
            linear_color_stop(theme::fade(background, 0.0), 0.0),
            linear_color_stop(theme::fade(background, 1.0), 1.0),
        ))
    };
    div()
        .relative()
        .flex_none()
        .w(px(theme::LYRICS_WIDTH))
        .h_full()
        .overflow_hidden()
        .bg(background)
        .child(list)
        .child(div().absolute().top_0().w_full().child(edge(0.0)))
        .child(div().absolute().bottom_0().w_full().child(edge(180.0)))
        .into_any_element()
}

/// Scrolls so the top of the current line sits at `FOCUS` of the panel, once the last frame
/// has measured where it is; asks for one more frame when it moved.
fn keep_in_focus(
    scroll: &ScrollHandle,
    current: Option<usize>,
    window: &mut Window,
    cx: &mut Context<Encore>,
) {
    let Some(index) = current else { return };
    // Child 0 is the room above the lines.
    let Some(line) = scroll.bounds_for_item(index + 1) else {
        return;
    };
    let panel = scroll.bounds();
    // GPUI keeps the children's bounds as laid out, before scrolling.
    let top_in_content = line.origin.y - panel.origin.y;
    let wanted = -(top_in_content - panel.size.height * FOCUS);
    if (wanted - scroll.offset().y).abs() > px(0.5) {
        scroll.set_offset(point(px(0.0), wanted));
        let entity = cx.entity();
        window.on_next_frame(move |_, cx| entity.update(cx, |_, cx| cx.notify()));
    }
}
