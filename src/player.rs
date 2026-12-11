//! The player bar at the bottom of the center column.

use iced::widget::{button, column, container, image, row, slider, space, text, tooltip};
use iced::{Center, Color, Element, Fill, border};
use rust_i18n::t;

use crate::clock::{self, Playback};
use crate::queue::Repeat;
use crate::rating::Rating;
use crate::song::Song;
use crate::{Message, theme};

/// Below this width the player bar puts the song above the buttons, so neither is squeezed.
pub const COMPACT_WIDTH: f32 = 1000.0;

/// The state of the player's buttons and sliders.
#[derive(Debug, Clone, Copy)]
pub struct Controls {
    /// How the playing song is rated; the buttons only work with `can_rate`.
    pub rating: crate::rating::Rating,
    pub can_rate: bool,
    /// Whether the music video shows, and whether a YouTube song plays so it can.
    pub video: bool,
    pub can_video: bool,
    /// The bar is narrow: the song goes on a row of its own above the buttons.
    pub compact: bool,
    /// The song in the bar is still downloading.
    pub loading: bool,
    /// Where the progress bar is being dragged to, in seconds.
    pub seeking: Option<f32>,
    /// From 0 to 100.
    pub volume: f32,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat: Repeat,
    /// A song is in the player: previous, play and next have something to act on.
    pub has_song: bool,
}

/// The progress bar, the transport buttons and the card of the track that is playing.
/// `format` is the playing file's format ("OPUS 152"), shown next to the song when known.
pub fn view<'a>(
    song: &'a Song,
    playback: &'a Playback,
    controls: Controls,
    format: Option<&'a str>,
) -> Element<'a, Message> {
    let divider = container(space())
        .width(Fill)
        .height(1)
        .style(|_| container::background(theme::line()));

    let content = column![
        progress(playback, controls.seeking),
        buttons(song, playback, controls, format)
    ]
    .spacing(10)
    .padding([10, 20]);

    container(column![divider, content])
        .width(Fill)
        .style(|_| container::background(theme::player_bg()))
        .into()
}

/// The progress bar: drag or click it to jump through the song.
pub(crate) fn progress(playback: &Playback, seeking: Option<f32>) -> Element<'static, Message> {
    let length = playback.duration.max(1) as f32;
    let position = seeking
        .unwrap_or(playback.elapsed as f32)
        .clamp(0.0, length);
    let elapsed = position as u32;
    let left = clock::remaining(elapsed, playback.duration);

    let bar = slider(0.0..=length, position, Message::Seeking)
        .on_release(Message::SeekDone)
        .height(14)
        .style(|_, status| theme::thin_slider(status, theme::text_primary()));

    row![
        time_label(clock::format_time(elapsed)),
        bar,
        time_label(format!("-{}", clock::format_time(left))),
    ]
    .spacing(12)
    .align_y(Center)
    .into()
}

fn time_label(label: String) -> Element<'static, Message> {
    text(label).size(11).color(theme::text_secondary()).into()
}

/// Shuffle, previous, play or pause, next, repeat, like and dislike.
pub(crate) fn transport(playback: &Playback, controls: Controls) -> Element<'static, Message> {
    let (play_icon, play_label): (&'static [u8], _) = if playback.is_playing {
        (include_bytes!("../assets/icons/pause.svg"), t!("tip.pause"))
    } else {
        (include_bytes!("../assets/icons/play.svg"), t!("tip.play"))
    };
    let rating_color = |rating| {
        if controls.rating == rating {
            theme::accent()
        } else {
            theme::text_secondary()
        }
    };
    let rate = |rating| {
        controls
            .can_rate
            .then_some(Message::Rating(crate::rating::Event::Pressed(rating)))
    };

    let repeat_icon: &'static [u8] = if controls.repeat == Repeat::One {
        include_bytes!("../assets/icons/repeat-one.svg")
    } else {
        include_bytes!("../assets/icons/repeat.svg")
    };
    row![
        icon_button(
            include_bytes!("../assets/icons/shuffle.svg"),
            t!("tip.shuffle"),
            toggle_color(controls.shuffle),
            18.0,
            Some(Message::ToggleShuffle)
        ),
        icon_button(
            include_bytes!("../assets/icons/previous.svg"),
            t!("tip.previous"),
            theme::text_primary(),
            18.0,
            controls.has_song.then_some(Message::Previous)
        ),
        icon_button(
            play_icon,
            play_label,
            theme::text_primary(),
            26.0,
            controls.has_song.then_some(Message::TogglePlay)
        ),
        icon_button(
            include_bytes!("../assets/icons/next.svg"),
            t!("tip.next"),
            theme::text_primary(),
            18.0,
            controls.has_song.then_some(Message::Next)
        ),
        icon_button(
            repeat_icon,
            t!("tip.repeat"),
            toggle_color(controls.repeat != Repeat::Off),
            18.0,
            Some(Message::CycleRepeat)
        ),
        icon_button(
            include_bytes!("../assets/icons/dislike.svg"),
            t!("tip.dislike"),
            rating_color(Rating::Dislike),
            18.0,
            rate(Rating::Dislike)
        ),
        icon_button(
            include_bytes!("../assets/icons/like.svg"),
            t!("tip.like"),
            rating_color(Rating::Like),
            18.0,
            rate(Rating::Like)
        ),
    ]
    .spacing(2)
    .align_y(Center)
    .into()
}

fn buttons<'a>(
    song: &'a Song,
    playback: &'a Playback,
    controls: Controls,
    format: Option<&'a str>,
) -> Element<'a, Message> {
    let (volume_icon, mute_label): (&'static [u8], _) = if controls.muted {
        (
            include_bytes!("../assets/icons/volume-muted.svg"),
            t!("tip.unmute"),
        )
    } else {
        (include_bytes!("../assets/icons/volume.svg"), t!("tip.mute"))
    };

    let transport = transport(playback, controls);

    let extras = row![
        crate::volume::bar(
            icon_button(
                volume_icon,
                mute_label,
                theme::text_secondary(),
                18.0,
                Some(Message::ToggleMute),
            ),
            controls,
        ),
        icon_button(
            include_bytes!("../assets/icons/equalizer.svg"),
            t!("tip.equalizer"),
            theme::text_secondary(),
            18.0,
            Some(Message::OpenSettings(crate::settings_view::Tab::Audio))
        ),
        icon_button(
            include_bytes!("../assets/icons/video.svg"),
            t!("tip.video"),
            toggle_color(controls.video),
            18.0,
            controls.can_video.then_some(Message::ToggleVideo)
        ),
        icon_button(
            include_bytes!("../assets/icons/miniplayer.svg"),
            t!("tip.mini_player"),
            theme::text_secondary(),
            18.0,
            Some(Message::ToggleMini)
        ),
        icon_button(
            include_bytes!("../assets/icons/fullscreen.svg"),
            t!("tip.full_screen"),
            theme::text_secondary(),
            18.0,
            Some(Message::ToggleImmersive)
        ),
    ]
    .spacing(8)
    .align_y(Center);

    if controls.compact {
        return column![
            now_playing(song, format, controls.loading),
            row![transport, space::horizontal(), extras].align_y(Center)
        ]
        .spacing(8)
        .into();
    }
    row![
        transport,
        now_playing(song, format, controls.loading),
        extras
    ]
    .spacing(14)
    .align_y(Center)
    .into()
}

fn now_playing<'a>(song: &'a Song, format: Option<&'a str>, loading: bool) -> Element<'a, Message> {
    let cover: Element<'_, Message> = match &song.cover {
        Some(handle) => image(handle.clone())
            .width(40)
            .height(40)
            .border_radius(5)
            .into(),
        None => container(space())
            .width(40)
            .height(40)
            .style(|_| theme::panel(theme::hero()))
            .into(),
    };

    let details = if song.is_nothing() {
        column![
            text(rust_i18n::t!("player.nothing_playing"))
                .size(14)
                .color(theme::text_secondary())
                .wrapping(iced::widget::text::Wrapping::None)
        ]
    } else {
        column![
            text(&song.title)
                .size(14)
                .wrapping(iced::widget::text::Wrapping::None),
            crate::artist_links::byline(song, 12.0, theme::text_secondary()),
        ]
    }
    .spacing(2)
    .width(Fill)
    .clip(true);

    let loading = loading.then(|| {
        text(rust_i18n::t!("queue.loading"))
            .size(12)
            .color(theme::accent())
            .wrapping(iced::widget::text::Wrapping::None)
    });
    let badge = format.filter(|_| loading.is_none()).map(|format| {
        container(text(format).size(10).color(theme::text_secondary()))
            .padding([2, 6])
            .style(|_| {
                container::Style::default().border(border::rounded(5).color(theme::line()).width(1))
            })
    });

    // Clicking the song opens the now playing page, like YouTube Music's player bar.
    let card = button(
        row![cover, details]
            .push(loading)
            .push(badge)
            .spacing(11)
            .align_y(Center),
    )
    .on_press_maybe(
        (!song.is_nothing()).then_some(Message::NowPlaying(crate::now_playing::Event::Toggle)),
    )
    .width(Fill)
    .padding([6, 10])
    .style(|_, status| {
        let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(theme::tint(if hover { 0.09 } else { 0.05 }).into()),
            text_color: theme::text_primary(),
            border: border::rounded(9).color(theme::line()).width(1),
            ..button::Style::default()
        }
    });
    let card = container(card).max_width(460);

    container(card).center_x(Fill).into()
}

/// The accent color for a button that is switched on.
fn toggle_color(on: bool) -> Color {
    if on {
        theme::accent()
    } else {
        theme::text_secondary()
    }
}

/// A round button with an icon, named by `label` under the pointer. Without a message it is
/// drawn but does nothing.
pub(crate) fn icon_button(
    bytes: &'static [u8],
    label: impl Into<String>,
    color: Color,
    size: f32,
    on_press: Option<Message>,
) -> Element<'static, Message> {
    let button = button(theme::icon(bytes, color, size))
        .on_press_maybe(on_press)
        .padding(8)
        .style(|_, status| button::Style {
            border: border::rounded(20),
            ..theme::flat_button(status, false)
        });
    theme::tip(button, label.into(), tooltip::Position::Top)
}
