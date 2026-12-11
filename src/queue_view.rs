//! The queue panel at the right of the window, in the lyrics panel's place: the song that is
//! playing and the songs that come after it, which can be played, moved up or taken out.

use std::borrow::Cow;

use iced::font::Weight;
use iced::widget::{Column, button, column, container, row, scrollable, space, text, toggler};
use iced::{Center, Element, Fill, Font};

use rust_i18n::t;

use crate::queue::Queue;
use crate::search::{Shared, picture, subtitle};
use crate::{Message, clock, lyrics, theme};

/// The panel for `queue`, with the autoplay switch.
pub fn view<'a>(queue: &'a Queue, autoplay: bool, shared: Shared<'a>) -> Element<'a, Message> {
    container(list(queue, autoplay, shared))
        .width(lyrics::WIDTH)
        .height(Fill)
        .style(|_| theme::panel(theme::lyrics_bg()))
        .into()
}

/// The queue as a scrollable list: the song playing, then what comes next.
/// How many of the songs up next the panel lists.
const SHOWN: usize = 100;

pub fn list<'a>(queue: &'a Queue, autoplay: bool, shared: Shared<'a>) -> Element<'a, Message> {
    let upcoming = queue.upcoming();
    let clear = (!upcoming.is_empty()).then(|| {
        button(
            text(t!("queue.clear"))
                .size(13)
                .color(theme::text_secondary()),
        )
        .on_press(Message::QueueClear)
        .padding([4, 10])
        .style(|_, status| theme::flat_button(status, false))
    });
    let header = row![heading(t!("queue.title"), 20.0), space::horizontal()]
        .push(clear)
        .align_y(Center);

    let mut content = column![header].spacing(10);
    match queue.playing() {
        Some(playing) => {
            content = content.push(label(t!("queue.now_playing"))).push(song(
                queue,
                playing,
                Place::Playing,
                shared,
            ));
            let count = label(match upcoming.len() {
                0 => t!("queue.nothing_up_next"),
                1 => t!("queue.up_next_one"),
                count => t!("queue.up_next_count", count = count),
            });
            content = content
                .push(row![count, space::horizontal(), autoplay_switch(autoplay)].align_y(Center));
            let first_suggested = upcoming.iter().position(|&index| queue.is_suggested(index));
            let mut rows = Column::new().spacing(2);
            // A shuffled playlist can queue a thousand songs; the panel lists the next ones
            // (it is rebuilt with every frame) and counts the rest.
            for (place, &index) in upcoming.iter().enumerate().take(SHOWN) {
                if Some(place) == first_suggested {
                    rows = rows.push(label(t!("queue.autoplay_similar")));
                }
                let place = if place == 0 {
                    Place::Next
                } else {
                    Place::Later
                };
                rows = rows.push(song(queue, index, place, shared));
            }
            content = content.push(rows);
            if upcoming.len() > SHOWN {
                content = content.push(label(t!(
                    "queue.more_songs",
                    count = upcoming.len() - SHOWN
                )));
            }
            if upcoming.is_empty() && autoplay {
                content = content.push(
                    text(t!("queue.autoplay_note"))
                        .size(13)
                        .color(theme::text_secondary()),
                );
            }
        }
        None => {
            content = content.push(
                text(t!("queue.empty"))
                    .size(13)
                    .color(theme::text_secondary()),
            );
        }
    }

    scrollable(content.padding([20, 16])).height(Fill).into()
}

/// Where a song is in the queue, which decides its buttons.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Playing,
    /// The first song up next: it already plays next, so it has no "play next" button.
    Next,
    Later,
}

/// One song: clicking it plays it; songs up next can be moved up or taken out.
fn song<'a>(
    queue: &'a Queue,
    index: usize,
    place: Place,
    shared: Shared<'a>,
) -> Element<'a, Message> {
    let Some(track) = queue.get(index) else {
        return space().into();
    };
    let details = column![
        text(&track.title).size(13).wrapping(text::Wrapping::None),
        text(subtitle(track))
            .size(12)
            .color(theme::text_secondary())
            .wrapping(text::Wrapping::None),
    ]
    .spacing(2)
    .width(Fill)
    .clip(true);

    let is_loading = shared.loading == Some(track.id.as_str());
    let right: Element<'a, Message> = if is_loading {
        text(t!("queue.loading"))
            .size(12)
            .color(theme::accent())
            .into()
    } else if place == Place::Playing {
        let duration = if track.duration == 0 {
            String::new()
        } else {
            clock::format_time(track.duration)
        };
        text(duration)
            .size(12)
            .color(theme::text_secondary())
            .into()
    } else {
        row![]
            .push((place == Place::Later).then(|| {
                small_button(
                    include_bytes!("../assets/icons/play-next.svg"),
                    t!("song_menu.play_next"),
                    Message::QueuePlayNext(index),
                )
            }))
            .push(small_button(
                include_bytes!("../assets/icons/close.svg"),
                t!("song_menu.remove_from_queue"),
                Message::QueueRemove(index),
            ))
            .spacing(2)
            .into()
    };

    let cover = picture(track.cover_url.as_deref(), 38.0, false, shared);
    let playing = place == Place::Playing;
    let row = button(row![cover, details, right].spacing(10).align_y(Center))
        .on_press_maybe((!playing).then_some(Message::QueueJump(index)))
        .width(Fill)
        .padding([5, 6])
        .style(move |_, status| theme::flat_button(status, playing));
    // A right click opens the song's menu.
    crate::context_area::ContextArea::new(row, move |at| {
        Message::SongMenu(crate::song_menu::Event::Open {
            track: track.clone(),
            place: crate::song_menu::Place::Queue {
                index,
                upcoming: !playing,
            },
            at,
        })
    })
    .into()
}

/// The switch that turns autoplay on and off.
fn autoplay_switch(on: bool) -> Element<'static, Message> {
    toggler(on)
        .label(t!("queue.autoplay"))
        .size(16)
        .text_size(12)
        .on_toggle(|_| Message::ToggleAutoplay)
        .style(theme::switch)
        .into()
}

/// A small icon button inside a song row, named by `label` under the pointer.
fn small_button(
    bytes: &'static [u8],
    label: Cow<'static, str>,
    message: Message,
) -> Element<'static, Message> {
    let button = button(theme::icon(bytes, theme::text_secondary(), 15.0))
        .on_press(message)
        .padding(5)
        .style(|_, status| theme::flat_button(status, false));
    theme::tip(button, label, iced::widget::tooltip::Position::Left)
}

fn label(label: Cow<'static, str>) -> Element<'static, Message> {
    container(
        text(label)
            .size(12)
            .font(Font {
                weight: Weight::Bold,
                ..theme::INTER
            })
            .color(theme::text_dim()),
    )
    .padding([8, 0])
    .into()
}

fn heading<'a>(label: impl text::IntoFragment<'a>, size: f32) -> Element<'a, Message> {
    text(label)
        .size(size)
        .font(Font {
            weight: Weight::Bold,
            ..theme::INTER
        })
        .into()
}
