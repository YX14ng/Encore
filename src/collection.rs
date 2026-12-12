//! An opened album, playlist or artist: a header with its image and a Play button, then its songs.

use iced::widget::{Row, button, column, row, scrollable, space, text};
use iced::{Center, Element, Fill};
use rust_i18n::t;

use crate::offline::{Event, Offline, State};
use crate::search::{self, Shared, Status};
use crate::song_order::{self, SongOrder};
use crate::virtual_list::Scroll;
use crate::youtube::{Collection, SearchTrack, TileKind};
use crate::{Message, playlists, theme};

/// The scrollable of the collection screen, scrolled back to the top when another opens.
pub const SCROLL_ID: &str = "collection";
/// Where the song list starts in the scrollable: the padding, the header, the search and order
/// bar and the space below each. Only a guide for which rows to build; a few pixels off are
/// covered by the overscan.
const LIST_TOP: f32 = 28.0 + 180.0 + 24.0 + 38.0 + 24.0;

/// The side of the cover in the header.
const COVER: f32 = 180.0;
/// The padding around the screen's content, left and right.
const PADDING: f32 = 32.0;
/// Below this width beside the cover for the title and buttons, the cover goes above them.
const MIN_DETAILS_WIDTH: f32 = 280.0;
/// The title's sizes, largest first: the largest that keeps it within two lines is taken.
const TITLE_SIZES: [f32; 3] = [34.0, 28.0, 22.0];

/// The collection screen, `width` wide, or its loading or error state, which `retry` loads
/// again. In the user's `own` playlist, songs can be taken out.
#[expect(clippy::too_many_arguments, reason = "one call site, plain data")]
pub fn view<'a>(
    width: f32,
    retry: Option<Message>,
    collection: Option<&'a Collection>,
    status: &'a Status,
    shared: Shared<'a>,
    offline: &'a Offline,
    own: bool,
    scroll: Scroll,
    songs: &'a SongOrder,
) -> Element<'a, Message> {
    if let (Status::Done, Some(collection)) = (status, collection)
        && let Some(page) = &collection.artist
    {
        return crate::artist::view(collection, page, shared, offline);
    }
    let content = match (status, collection) {
        (Status::Failed(error), _) => {
            column![crate::failed::view(
                t!("collection.open_failed", error = error),
                retry
            )]
        }
        (_, Some(collection)) => loaded(width, collection, shared, offline, own, scroll, songs),
        _ => column![theme::note(t!("search.loading"))],
    };

    scrollable(content.spacing(24).padding([28.0, PADDING]))
        .id(SCROLL_ID)
        .on_scroll(|viewport| {
            Message::CollectionScrolled(Scroll {
                offset: viewport.absolute_offset().y,
                height: viewport.bounds().height,
            })
        })
        .height(Fill)
        .into()
}

fn loaded<'a>(
    width: f32,
    collection: &'a Collection,
    shared: Shared<'a>,
    offline: &'a Offline,
    own: bool,
    scroll: Scroll,
    songs: &'a SongOrder,
) -> iced::widget::Column<'a, Message> {
    let round = collection.kind == TileKind::Artist;
    let kind = match collection.kind {
        TileKind::Album => t!("collection.kind_album"),
        TileKind::Artist => t!("collection.kind_artist"),
        TileKind::Playlist => t!("collection.kind_playlist"),
        TileKind::Radio => t!("collection.kind_mix"),
    };

    let content_width = (width - 2.0 * PADDING).max(0.0);
    let beside = content_width - COVER - 24.0 >= MIN_DETAILS_WIDTH;
    let details_width = if beside {
        content_width - COVER - 24.0
    } else {
        content_width
    };

    let details = column![
        text(kind).size(11).color(theme::text_secondary()),
        text(&collection.title)
            .size(title_size(&collection.title, details_width))
            .wrapping(text::Wrapping::WordOrGlyph)
            .font(theme::BOLD),
        text(&collection.subtitle)
            .size(13)
            .color(theme::text_secondary()),
        text(t!("search.song_count", count = collection.tracks.len()))
            .size(13)
            .color(theme::text_secondary()),
        space().height(8),
        play_buttons(&collection.tracks, songs.order())
            .push(download_button(collection, offline))
            .push((collection.kind == TileKind::Playlist).then(|| cover_button(collection)))
            // Long labels (German, Russian) go on to a second line rather than out of sight.
            .wrap()
            .vertical_spacing(8),
    ]
    .push(
        offline
            .error()
            .map(|error| text(error).size(12).color(theme::accent())),
    )
    .spacing(4);

    let cover = search::cover_picture(
        &collection.id,
        collection.image_url.as_deref(),
        COVER,
        round,
        shared,
    );
    // In a narrow window the cover goes above, so the title keeps room to be read.
    let header: Element<'a, Message> = if beside {
        row![cover, details].spacing(24).align_y(Center).into()
    } else {
        column![cover, details].spacing(16).into()
    };

    if collection.tracks.is_empty() {
        return column![header, theme::note(t!("collection.no_songs"))].width(Fill);
    }
    let total = collection.tracks.len();
    let list: iced::Element<'a, Message> = if songs.shown(total) == 0 {
        theme::note(t!("songs.no_match")).into()
    } else {
        let rows = rows_in_sight(scroll, songs.shown(total));
        let own = own.then_some(collection.id.as_str());
        search::long_track_list(&collection.tracks, songs.order(), own, rows, shared)
    };

    column![header, song_order::toolbar(songs, total), list].width(Fill)
}

/// The largest title size at which `title` takes at most two lines of `width`.
pub(crate) fn title_size(title: &str, width: f32) -> f32 {
    // In ems: Inter's bold letters average a little over half their size, CJK ones a whole.
    let ems: f32 = title
        .chars()
        .map(|c| if c >= '\u{2e80}' { 1.0 } else { 0.56 })
        .sum();
    let lines = |size: f32| (ems * size / width.max(1.0)).ceil();
    TITLE_SIZES
        .into_iter()
        .find(|&size| lines(size) <= 2.0)
        .unwrap_or(TITLE_SIZES[TITLE_SIZES.len() - 1])
}

/// The songs of the collection in sight when scrolled to `scroll`.
pub fn rows_in_sight(scroll: Scroll, count: usize) -> std::ops::Range<usize> {
    search::song_rows_in_sight(scroll, LIST_TOP, count)
}

/// Opens the dialog to give the playlist a cover of the user's own.
fn cover_button(collection: &Collection) -> Element<'_, Message> {
    button(text(t!("collection.cover")).size(14))
        .on_press(Message::Playlist(playlists::Event::OpenCover {
            id: crate::playlists::edit::bare_id(&collection.id).to_string(),
            title: collection.title.clone(),
        }))
        .padding([8, 18])
        .style(|_, status| crate::buttons::outlined_style(status))
        .into()
}

/// Download, the progress while downloading, or Remove download once it is on disk.
/// `button` sending what `message` makes when pressed, or disabled without it. The message is
/// made only on a press: those of a collection copy all of its songs.
fn pressable<'a>(
    button: button::Button<'a, Message>,
    message: Option<impl Fn() -> Message + 'a>,
) -> button::Button<'a, Message> {
    match message {
        Some(message) => button.on_press_with(message),
        None => button,
    }
}

/// Play (from the first song, or a random one with shuffle on) and Shuffle (random order from
/// a random song, leaving shuffle on) for a list of songs. The messages copy the songs, so they
/// are made only when a button is pressed.
/// Play and Shuffle for `tracks`, as shown: in `order` (a search or another order) if given.
pub(crate) fn play_buttons(
    tracks: &[SearchTrack],
    order: Option<std::sync::Arc<[usize]>>,
) -> Row<'_, Message> {
    let has_songs = order
        .as_ref()
        .map_or(!tracks.is_empty(), |order| !order.is_empty());
    let shown = move |order: &Option<std::sync::Arc<[usize]>>| match order {
        Some(order) => search::in_order(tracks, order),
        None => tracks.to_vec(),
    };
    let shuffle_order = order.clone();
    let play = pressable(
        button(text(t!("search.play")).size(14)),
        has_songs.then_some(move || Message::PlayAll(shown(&order), false)),
    )
    .padding([8, 22])
    .style(|_, status| crate::buttons::accent_style(status));
    let shuffle = pressable(
        button(
            row![
                theme::icon(
                    include_bytes!("../assets/icons/shuffle.svg"),
                    theme::text_primary(),
                    16.0
                ),
                text(t!("collection.shuffle")).size(14),
            ]
            .spacing(8)
            .align_y(Center),
        ),
        has_songs.then_some(move || Message::PlayAll(shown(&shuffle_order), true)),
    )
    .padding([8, 18])
    .style(|_, status| crate::buttons::outlined_style(status));
    row![play, shuffle].spacing(10)
}

pub(crate) fn download_button<'a>(
    collection: &'a Collection,
    offline: &'a Offline,
) -> Element<'a, Message> {
    let state = offline.state(&collection.id);
    let label = match state {
        State::NotDownloaded => t!("collection.download"),
        State::Preparing => t!("collection.preparing"),
        State::Waiting => t!("collection.waiting"),
        State::Downloading { done, total } => {
            t!("collection.downloading", done = done, total = total)
        }
        State::Downloaded => t!("collection.downloaded"),
        State::Incomplete { missing } => t!("collection.download_missing", missing = missing),
        State::Outdated(changes) => t!(
            "collection.update",
            added = changes.added,
            removed = changes.removed
        ),
    };
    let id = || collection.id.clone();
    if state == State::Downloaded && offline.is_asking(&collection.id) {
        return row![
            crate::buttons::accent(
                t!("collection.remove_download"),
                Message::Downloads(Event::Remove(id()))
            ),
            crate::buttons::outlined(t!("collection.keep"), Message::Downloads(Event::Keep)),
        ]
        .spacing(10)
        .into();
    }
    let message = match state {
        State::NotDownloaded => !collection.tracks.is_empty(),
        State::Preparing | State::Waiting | State::Downloading { .. } => false,
        State::Downloaded | State::Incomplete { .. } | State::Outdated(_) => true,
    }
    .then_some(move || match state {
        State::Downloaded => Message::Downloads(Event::AskToRemove(id())),
        State::Outdated(_) => Message::Downloads(Event::Update(id())),
        _ => Message::Downloads(Event::Download(collection.clone())),
    });
    // A download on its way can be stopped; what it downloaded goes with it.
    let cancel = matches!(state, State::Waiting | State::Downloading { .. }).then(|| {
        crate::buttons::outlined(
            t!("collection.cancel_download"),
            Message::Downloads(Event::Remove(id())),
        )
    });

    let main = pressable(
        button(
            row![
                theme::icon(
                    include_bytes!("../assets/icons/download.svg"),
                    theme::text_primary(),
                    16.0
                ),
                text(label).size(14),
            ]
            .spacing(8)
            .align_y(Center),
        ),
        message,
    )
    .padding([8, 18])
    .style(|_, status| crate::buttons::outlined_style(status));
    row![main].push(cancel).spacing(10).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_title_gets_smaller_to_stay_within_two_lines() {
        assert_eq!(title_size("Route 40", 500.0), 34.0);
        let long = "Saigonikaidanwo (Special Edition) [Deluxe Anniversary Remaster]";
        assert_eq!(title_size(long, 900.0), 34.0, "room for it");
        assert_eq!(title_size(long, 560.0), 28.0);
        assert_eq!(
            title_size(long, 300.0),
            22.0,
            "the smallest, even past two lines"
        );
        assert!(title_size("最後に階段を上る日のためのスペシャルエディション", 400.0) < 34.0);
    }
}
