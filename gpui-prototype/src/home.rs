//! The home screen: the blurred cover with the greeting, the recently played songs and the
//! mixes (`src/home.rs`, the sample sections shown while signed out).

use gpui::{
    AnyElement, Div, FontWeight, IntoElement, ObjectFit, ParentElement, Styled, div, img,
    linear_color_stop, linear_gradient, prelude::*, px, relative,
};

use crate::data::Card;
use crate::shell::Encore;
use crate::{assets, theme};

const HERO_HEIGHT: f32 = 330.0;
const RECENT_MIN_WIDTH: f32 = 300.0;

pub fn greeting(hour: u32) -> &'static str {
    match hour {
        5..=11 => "Good morning",
        12..=19 => "Good afternoon",
        _ => "Good evening",
    }
}

/// How many recent songs go side by side in a center column `width` wide.
pub fn recent_columns(width: f32) -> usize {
    ((width - 64.0) / RECENT_MIN_WIDTH).floor().clamp(1.0, 3.0) as usize
}

pub fn view(encore: &Encore, width: f32) -> AnyElement {
    div()
        .id("home")
        .flex()
        .flex_col()
        .flex_1()
        .overflow_y_scroll()
        .child(hero(encore))
        .child(section(
            "Recently played",
            recents_grid(&encore.sample.recents, recent_columns(width)),
        ))
        .child(section("Mixed for you", mixes_row(&encore.sample.mixes)))
        .into_any_element()
}

/// The blurred cover of the song playing, fading into the column, with the greeting on it.
fn hero(encore: &Encore) -> Div {
    let background = match &encore.backdrop {
        Some(image) => img(image.clone())
            .absolute()
            .size_full()
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        None => div()
            .absolute()
            .size_full()
            .bg(theme::hero())
            .into_any_element(),
    };
    let center = theme::center();
    // iced's fade has three stops (clear, half at 60%, solid); GPUI's gradients take two, so
    // it is two gradients stacked.
    let fade = div()
        .absolute()
        .size_full()
        .flex()
        .flex_col()
        .child(div().h(relative(0.6)).w_full().bg(linear_gradient(
            180.0,
            linear_color_stop(theme::fade(center, 0.0), 0.0),
            linear_color_stop(theme::fade(center, 0.5), 1.0),
        )))
        .child(div().flex_1().w_full().bg(linear_gradient(
            180.0,
            linear_color_stop(theme::fade(center, 0.5), 0.0),
            linear_color_stop(theme::fade(center, 1.0), 1.0),
        )));
    div()
        .relative()
        .flex_none()
        .w_full()
        .h(px(HERO_HEIGHT))
        .overflow_hidden()
        .child(background)
        .child(fade)
        .child(
            div()
                .absolute()
                .bottom(px(22.0))
                .left(px(32.0))
                .text_size(px(40.0))
                .font_weight(FontWeight::BOLD)
                .child(greeting(encore.hour)),
        )
}

fn section(title: &'static str, body: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .px(px(32.0))
        .py(px(12.0))
        .child(
            div()
                .text_size(px(18.0))
                .font_weight(FontWeight::BOLD)
                .child(title),
        )
        .child(body)
}

fn recents_grid(recents: &[Card], columns: usize) -> Div {
    let mut grid = div().flex().flex_col();
    for chunk in recents.chunks(columns) {
        let mut row = div().flex().gap(px(18.0));
        for card in chunk {
            row = row.child(recent_row(card));
        }
        // A short last row keeps the width of a full one.
        for _ in chunk.len()..columns {
            row = row.child(div().flex_1());
        }
        grid = grid.child(row);
    }
    grid
}

fn recent_row(card: &Card) -> Div {
    div()
        .flex()
        .flex_1()
        .items_center()
        .gap(px(12.0))
        .px(px(6.0))
        .py(px(9.0))
        .child(cover(card, 44.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .flex_1()
                .overflow_hidden()
                .whitespace_nowrap()
                .child(div().text_size(px(14.0)).child(card.title.clone()))
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(theme::text_secondary())
                        .child(card.subtitle.clone()),
                ),
        )
        .child(div().text_color(theme::accent()).child("···"))
}

fn mixes_row(mixes: &[Card]) -> impl IntoElement {
    let mut cards = div().id("mixes").flex().gap(px(16.0)).overflow_x_scroll();
    for card in mixes {
        cards = cards.child(mix_card(card));
    }
    cards
}

fn mix_card(card: &Card) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .w(px(150.0))
        .overflow_hidden()
        .whitespace_nowrap()
        .child(cover(card, 150.0))
        .child(div().h(px(8.0)))
        .child(div().text_size(px(13.0)).child(card.title.clone()))
        .child(
            div()
                .text_size(px(12.0))
                .text_color(theme::text_secondary())
                .child(card.subtitle.clone()),
        )
}

fn cover(card: &Card, size: f32) -> impl IntoElement {
    img(assets::cover(&card.cover))
        .flex_none()
        .size(px(size))
        .rounded(px(5.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_songs_take_as_many_columns_as_fit() {
        assert_eq!(recent_columns(1300.0 - 236.0 - 300.0), 2);
        assert_eq!(recent_columns(1600.0), 3);
        assert_eq!(recent_columns(300.0), 1);
    }
}
