//! The player bar under the center column: the progress, the transport buttons, the song
//! playing and the volume and view buttons (`src/player.rs`).

use gpui::{
    AnyElement, Context, Div, ElementId, FontWeight, IntoElement, ParentElement, Rgba, Styled, div,
    img, prelude::*, px, relative, svg,
};

use crate::shell::Encore;
use crate::{assets, data, theme};

pub fn view(encore: &Encore, cx: &mut Context<Encore>) -> AnyElement {
    let track = encore.track();
    let fraction = encore.elapsed as f32 / track.duration.max(1) as f32;
    let progress = div()
        .flex()
        .items_center()
        .gap(px(12.0))
        .child(time(data::clock(encore.elapsed)))
        .child(rail(fraction, theme::text()).flex_1())
        .child(time(format!(
            "-{}",
            data::clock(track.duration.saturating_sub(encore.elapsed))
        )));

    let play = if encore.playing { "pause" } else { "play" };
    let transport = div()
        .flex()
        .items_center()
        .gap(px(2.0))
        .child(icon_button("shuffle", theme::text_secondary(), 18.0))
        .child(icon_button("previous", theme::text(), 18.0))
        .child(
            icon_button(play, theme::text(), 26.0).on_click(cx.listener(|encore, _, _, cx| {
                encore.playing = !encore.playing;
                cx.notify();
            })),
        )
        .child(icon_button("next", theme::text(), 18.0))
        .child(icon_button("repeat", theme::text_secondary(), 18.0))
        .child(icon_button("dislike", theme::text_secondary(), 18.0))
        .child(icon_button("like", theme::text_secondary(), 18.0));

    let extras = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .items_center()
                .child(icon_button("volume", theme::text_secondary(), 18.0))
                .child(rail(0.8, theme::text_secondary()).w(px(90.0))),
        )
        .child(icon_button("equalizer", theme::text_secondary(), 18.0))
        .child(icon_button("video", theme::text_secondary(), 18.0))
        .child(icon_button("miniplayer", theme::text_secondary(), 18.0))
        .child(icon_button("fullscreen", theme::text_secondary(), 18.0));

    let buttons = div()
        .flex()
        .items_center()
        .gap(px(14.0))
        .child(transport)
        .child(now_playing(encore))
        .child(extras);

    div()
        .flex()
        .flex_col()
        .w_full()
        .bg(theme::player())
        .child(div().w_full().h(px(1.0)).bg(theme::line()))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .px(px(20.0))
                .py(px(10.0))
                .child(progress)
                .child(buttons),
        )
        .into_any_element()
}

fn time(label: String) -> Div {
    div()
        .text_size(px(11.0))
        .text_color(theme::text_secondary())
        .child(label)
}

/// A 4-pixel rail filled up to `fraction`, as the iced slider draws it at rest.
fn rail(fraction: f32, fill: Rgba) -> Div {
    div().h(px(14.0)).flex().items_center().child(
        div()
            .w_full()
            .h(px(4.0))
            .rounded(px(4.0))
            .bg(theme::tint(0.14))
            .child(
                div()
                    .h_full()
                    .w(relative(fraction.clamp(0.0, 1.0)))
                    .rounded(px(4.0))
                    .bg(fill),
            ),
    )
}

/// The card with the cover, title and artist of the song playing, centered between the
/// buttons and at most 460 wide.
fn now_playing(encore: &Encore) -> Div {
    let track = encore.track();
    let card = div()
        .id("now-playing")
        .flex()
        .items_center()
        .gap(px(11.0))
        .w_full()
        .max_w(px(460.0))
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(9.0))
        .border_1()
        .border_color(theme::line())
        .bg(theme::tint(0.05))
        .hover(|style| style.bg(theme::tint(0.09)))
        .child(
            img(assets::cover(&track.cover))
                .size(px(40.0))
                .rounded(px(5.0)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .flex_1()
                .overflow_hidden()
                .whitespace_nowrap()
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::NORMAL)
                        .child(track.title.clone()),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(theme::text_secondary())
                        .child(format!("{} · {}", track.artist, track.album)),
                ),
        );
    div().flex().flex_1().justify_center().child(card)
}

fn icon_button(icon: &'static str, color: Rgba, size: f32) -> gpui::Stateful<Div> {
    div()
        .id(ElementId::Name(format!("player-{icon}").into()))
        .p(px(8.0))
        .rounded(px(7.0))
        .hover(|style| style.bg(theme::tint(0.06)))
        .child(
            svg()
                .path(assets::icon(icon))
                .size(px(size))
                .text_color(color),
        )
}
