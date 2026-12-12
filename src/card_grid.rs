//! Long grids of cards (a library of hundreds of albums) that only build the rows in sight, as
//! `virtual_list` does for songs. Every card is `CARD_HEIGHT` tall so the rows can be counted,
//! and the columns come from the width the grid has.

use std::ops::Range;

use iced::widget::{Row, container};
use iced::{Element, Padding};

use crate::virtual_list::{self, Scroll};

/// A card's size: the picture, the button's padding around it, and the title and subtitle.
pub const CARD_WIDTH: f32 = crate::search::CARD_SIZE + 2.0 * CARD_PADDING;
pub const CARD_HEIGHT: f32 = 2.0 * CARD_PADDING + crate::search::CARD_SIZE + 6.0 + 17.0 + 16.0;
/// The button's padding around a card.
pub const CARD_PADDING: f32 = 6.0;
/// The room between cards, across and down.
pub const SPACING: f32 = 16.0;
pub const ROW_SPACING: f32 = 20.0;
/// What the library screens put around their content on each side.
const SIDE_PADDING: f32 = 32.0;

/// How many cards fit side by side in a screen `width` wide (at least one).
pub fn columns(width: f32) -> usize {
    let room = width - 2.0 * SIDE_PADDING;
    (((room + SPACING) / (CARD_WIDTH + SPACING)).floor() as usize).max(1)
}

/// The cards of a grid of `count` that are in sight (plus a margin) when scrolled to
/// `scroll`, for a grid starting `top` pixels into its scrollable in a screen `width` wide.
pub fn in_sight(scroll: Scroll, top: f32, width: f32, count: usize) -> Range<usize> {
    let columns = columns(width);
    let rows = count.div_ceil(columns);
    let shown = virtual_list::visible(scroll, top, CARD_HEIGHT + ROW_SPACING, rows);
    (shown.start * columns).min(count)..(shown.end * columns).min(count)
}

/// The grid: space for the rows above, the rows in sight made of `card`s, space for the rows
/// below.
pub fn view<'a, Message: 'a>(
    count: usize,
    scroll: Scroll,
    top: f32,
    width: f32,
    card: impl Fn(usize) -> Element<'a, Message>,
) -> Element<'a, Message> {
    let columns = columns(width);
    let rows = count.div_ceil(columns);
    let row_height = CARD_HEIGHT + ROW_SPACING;
    let in_sight = virtual_list::visible(scroll, top, row_height, rows);
    virtual_list::view(rows, in_sight, row_height, |row| {
        let cards = (row * columns..((row + 1) * columns).min(count)).map(&card);
        // The room under each row is part of it, so every row is `row_height` tall.
        container(Row::with_children(cards).spacing(SPACING))
            .padding(Padding {
                bottom: ROW_SPACING,
                ..Padding::ZERO
            })
            .into()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_columns_follow_the_width() {
        // Five cards of 172 with 16 between take 924, plus the sides.
        assert_eq!(columns(924.0 + 64.0), 5);
        assert_eq!(columns(923.0 + 64.0), 4);
        assert_eq!(columns(100.0), 1);
    }

    #[test]
    fn only_the_rows_in_sight_and_a_margin_are_built() {
        let scroll = |offset| Scroll {
            offset,
            height: 800.0,
        };
        let width = 924.0 + 64.0;
        // At the top of 1000 cards: 5 a row, the rows in sight and 15 more.
        let top = in_sight(scroll(0.0), 86.0, width, 1000);
        assert_eq!(top.start, 0);
        assert!(top.end < 200, "{top:?}");
        // Far down, none of the first ones.
        let down = in_sight(
            scroll(50.0 * (CARD_HEIGHT + ROW_SPACING)),
            86.0,
            width,
            1000,
        );
        assert!(down.start > 100, "{down:?}");
        assert_eq!(down.start % 5, 0, "whole rows");
        // A short grid is built whole.
        assert_eq!(in_sight(scroll(0.0), 86.0, width, 7), 0..7);
    }
}
