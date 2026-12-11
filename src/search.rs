//! The search results screen, laid out like YouTube Music: filter chips, the top result, and a
//! section per category. Also the song rows and cards shared with the collection screen.

use std::collections::HashMap;

use iced::font::Weight;
use iced::widget::{Column, Row, button, column, container, image, row, scrollable, space, text};
use iced::{Center, Element, Fill, Font, border};
use rust_i18n::t;

use crate::youtube::{Collection, SearchPage, SearchTrack, Tile, TileKind, TopResult};
use crate::{Message, clock, playlists, theme};

/// How many songs or videos the "All" view shows before "Show all".
const PREVIEW_ROWS: usize = 4;
/// Cards per row in a full album, artist or playlist list.
/// The size of a card's image.
const CARD_SIZE: f32 = 160.0;

/// Where a search (or opening a collection) is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Idle,
    Loading,
    Done,
    Failed(String),
}

/// The chips at the top of the results.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    All,
    Songs,
    Videos,
    Albums,
    Artists,
    Playlists,
}

/// Each chip's filter and the key of its label.
const FILTERS: [(Filter, &str); 6] = [
    (Filter::All, "search.all"),
    (Filter::Songs, "library.songs"),
    (Filter::Videos, "search.videos"),
    (Filter::Albums, "library.albums"),
    (Filter::Artists, "library.artists"),
    (Filter::Playlists, "search.playlists"),
];

/// Images and playback state that rows and cards need.
#[derive(Clone, Copy)]
pub struct Shared<'a> {
    pub images: &'a HashMap<String, crate::picture::Picture>,
    /// The covers the user picked for playlists, by playlist id.
    pub covers: &'a HashMap<String, crate::picture::Picture>,
    /// The song being downloaded before it can play.
    pub loading: Option<&'a str>,
    /// The song that is playing.
    pub playing: Option<&'a str>,
}

/// What the results screen draws.
pub struct Results<'a> {
    pub query: &'a str,
    pub status: &'a Status,
    pub page: &'a SearchPage,
    pub filter: Filter,
    pub error: Option<&'a str>,
    pub shared: Shared<'a>,
}

/// The results screen.
pub fn view(results: Results<'_>) -> Element<'_, Message> {
    let shared = results.shared;
    let page = results.page;

    let mut content = column![
        heading(t!("search.results_for", query = results.query)),
        chips(results.filter),
    ]
    .spacing(18)
    .padding([28, 32]);

    if let Some(error) = results.error {
        content = content.push(note(t!("search.play_failed", error = error)));
    }

    match results.status {
        Status::Idle => {}
        Status::Loading => content = content.push(note(t!("search.searching"))),
        Status::Failed(error) => content = content.push(note(t!("search.failed", error = error))),
        Status::Done => {
            content = match results.filter {
                Filter::All => all_sections(content, page, shared),
                Filter::Songs => content.push(track_list(&page.songs, None, shared)),
                Filter::Videos => content.push(track_list(&page.videos, None, shared)),
                Filter::Albums => content.push(card_grid(&page.albums, shared)),
                Filter::Artists => content.push(card_grid(&page.artists, shared)),
                Filter::Playlists => content.push(card_grid(&page.playlists, shared)),
            };
        }
    }

    scrollable(content).height(Fill).into()
}

fn all_sections<'a>(
    mut content: Column<'a, Message>,
    page: &'a SearchPage,
    shared: Shared<'a>,
) -> Column<'a, Message> {
    if page.top.is_none()
        && page.songs.is_empty()
        && page.albums.is_empty()
        && page.artists.is_empty()
    {
        return content.push(note(t!("search.nothing_found")));
    }
    if let Some(top) = &page.top {
        content = content.push(section(
            t!("search.top_result"),
            None,
            top_card(top, shared),
        ));
    }
    if !page.songs.is_empty() {
        let list = track_list(&page.songs, Some(PREVIEW_ROWS), shared);
        content = content.push(section(t!("library.songs"), Some(Filter::Songs), list));
    }
    if !page.albums.is_empty() {
        content = content.push(section(
            t!("library.albums"),
            Some(Filter::Albums),
            shelf(&page.albums, shared),
        ));
    }
    if !page.artists.is_empty() {
        let artists = shelf(&page.artists, shared);
        content = content.push(section(
            t!("library.artists"),
            Some(Filter::Artists),
            artists,
        ));
    }
    if !page.videos.is_empty() {
        let list = track_list(&page.videos, Some(PREVIEW_ROWS), shared);
        content = content.push(section(t!("search.videos"), Some(Filter::Videos), list));
    }
    if !page.playlists.is_empty() {
        let playlists = shelf(&page.playlists, shared);
        content = content.push(section(
            t!("search.playlists"),
            Some(Filter::Playlists),
            playlists,
        ));
    }
    content
}

fn chips(selected: Filter) -> Element<'static, Message> {
    let chips = FILTERS.iter().map(|&(filter, key)| {
        let active = filter == selected;
        button(text(t!(key)).size(13))
            .on_press(Message::SetFilter(filter))
            .padding([6, 14])
            .style(move |_, status| {
                let mut style = theme::flat_button(status, false);
                style.border = border::rounded(16).color(theme::line()).width(1);
                if active {
                    style.background = Some(theme::text_primary().into());
                    style.text_color = theme::center_bg();
                } else if style.background.is_none() {
                    style.background = Some(theme::tint(0.06).into());
                }
                style
            })
            .into()
    });
    Row::with_children(chips).spacing(8).into()
}

fn section<'a>(
    title: impl text::IntoFragment<'a>,
    show_all: Option<Filter>,
    body: Element<'a, Message>,
) -> Element<'a, Message> {
    let header = row![text(title).size(20).font(bold()), space::horizontal()]
        .push(show_all.map(|filter| {
            button(
                text(t!("search.show_all"))
                    .size(13)
                    .color(theme::text_secondary()),
            )
            .on_press(Message::SetFilter(filter))
            .padding([4, 10])
            .style(|_, status| theme::flat_button(status, false))
        }))
        .align_y(Center);

    column![header, body].spacing(10).into()
}

fn top_card<'a>(top: &'a TopResult, shared: Shared<'a>) -> Element<'a, Message> {
    let (title, subtitle, image_url, round, open) = match top {
        TopResult::Track(track) => (
            track.title.as_str(),
            t!("search.song_by", artist = track.artist).into_owned(),
            track.cover_url.as_deref(),
            false,
            // A song's card plays it, like an album's or artist's opens it.
            Message::PlayTop,
        ),
        TopResult::Tile(tile) => (
            tile.title.as_str(),
            tile.subtitle.clone(),
            tile.image_url.as_deref(),
            tile.kind == TileKind::Artist,
            Message::OpenTile(tile.clone()),
        ),
    };

    let play = button(
        text(t!("search.play"))
            .size(14)
            .color(theme::text_primary()),
    )
    .on_press(Message::PlayTop)
    .padding([8, 22])
    .style(|_, status| {
        let mut style = theme::flat_button(status, false);
        style.background = Some(theme::accent().into());
        style.border = border::rounded(18);
        style
    });

    let details = column![
        text(title).size(26).font(bold()),
        text(subtitle).size(13).color(theme::text_secondary()),
        space().height(8),
        play,
    ]
    .spacing(4);

    let card = row![picture(image_url, 120.0, round, shared), details]
        .spacing(20)
        .align_y(Center);

    button(card)
        .on_press(open)
        .padding(16)
        .style(|_, status| {
            let mut style = theme::flat_button(status, false);
            style.background = Some(theme::tint(0.05).into());
            style.border = border::rounded(12).color(theme::line()).width(1);
            style
        })
        .into()
}

/// How tall a song row is.
pub const SONG_ROW_HEIGHT: f32 = 56.0;
/// The space between song rows.
const SONG_ROW_SPACING: f32 = 2.0;

/// The songs of a long list (`in_playlist` when it is the user's own playlist), building only
/// the rows in `rows` (see `virtual_list`).
/// A long list of song rows, only those in `rows` built. `order` lists the positions in
/// `tracks` to show, in order (a search or another order), or `None` for all as they are;
/// clicking a row plays the songs as shown.
pub fn long_track_list<'a>(
    tracks: &'a [SearchTrack],
    order: Option<std::sync::Arc<[usize]>>,
    in_playlist: Option<&'a str>,
    rows: std::ops::Range<usize>,
    shared: Shared<'a>,
) -> Element<'a, Message> {
    let count = order.as_ref().map_or(tracks.len(), |order| order.len());
    crate::virtual_list::view(
        count,
        rows,
        SONG_ROW_HEIGHT + SONG_ROW_SPACING,
        move |shown| {
            let row = match &order {
                Some(order) => song_row(
                    tracks,
                    order[shown],
                    Some((order.clone(), shown)),
                    in_playlist,
                    shared,
                ),
                None => song_row(tracks, shown, None, in_playlist, shared),
            };
            iced::widget::container(row)
                .padding(iced::Padding::default().bottom(SONG_ROW_SPACING))
                .into()
        },
    )
}

/// The songs of `tracks` in `order`.
pub fn in_order(tracks: &[SearchTrack], order: &[usize]) -> Vec<SearchTrack> {
    order.iter().map(|&index| tracks[index].clone()).collect()
}

/// The rows a long song list builds when scrolled to `scroll`, starting `top` pixels into its
/// scrollable.
pub fn song_rows_in_sight(
    scroll: crate::virtual_list::Scroll,
    top: f32,
    count: usize,
) -> std::ops::Range<usize> {
    crate::virtual_list::visible(scroll, top, SONG_ROW_HEIGHT + SONG_ROW_SPACING, count)
}

/// A list of song rows. Clicking a row plays the list from that song.
pub fn track_list<'a>(
    tracks: &'a [SearchTrack],
    limit: Option<usize>,
    shared: Shared<'a>,
) -> Element<'a, Message> {
    let shown = limit.unwrap_or(tracks.len()).min(tracks.len());
    let rows = (0..shown).map(|index| song_row(tracks, index, None, None, shared));
    Column::with_children(rows).spacing(2).into()
}

/// One song row; clicking it plays `tracks` from `index`, its + adds the song to the queue
/// and the button beside it to a playlist.
pub fn track_row<'a>(
    tracks: &'a [SearchTrack],
    index: usize,
    shared: Shared<'a>,
) -> Element<'a, Message> {
    song_row(tracks, index, None, None, shared)
}

/// A song row for song `index` of `tracks`; inside the user's playlist `in_playlist` it also
/// has a button to take the song out. `shown` is the order on screen and the row's place in
/// it, when the list is searched or ordered: clicking plays the songs in that order.
fn song_row<'a>(
    tracks: &'a [SearchTrack],
    index: usize,
    shown: Option<(std::sync::Arc<[usize]>, usize)>,
    in_playlist: Option<&'a str>,
    shared: Shared<'a>,
) -> Element<'a, Message> {
    let track = &tracks[index];
    // One line each, cut at the row's edge: long titles must not stretch the row.
    let details = column![
        text(&track.title)
            .size(14)
            .wrapping(iced::widget::text::Wrapping::None),
        text(subtitle(track))
            .size(12)
            .color(theme::text_secondary())
            .wrapping(iced::widget::text::Wrapping::None),
    ]
    .spacing(2)
    .width(Fill)
    .clip(true);

    let is_loading = shared.loading == Some(track.id.as_str());
    let is_playing = shared.playing == Some(track.id.as_str());
    let right = if is_loading {
        text(t!("search.loading")).size(12).color(theme::accent())
    } else {
        // Some lists (an artist's top songs) come without durations.
        let duration = if track.duration == 0 {
            String::new()
        } else {
            clock::format_time(track.duration)
        };
        text(duration).size(12).color(theme::text_secondary())
    };

    let add = row_button(
        include_bytes!("../assets/icons/plus.svg"),
        t!("song_menu.add_to_queue"),
        move || Message::AddToQueue(track.clone()),
    );
    let save = row_button(
        include_bytes!("../assets/icons/playlist-add.svg"),
        t!("song_menu.add_to_playlist"),
        move || Message::Playlist(playlists::Event::OpenAddTo(track.clone())),
    );
    let take_out = in_playlist.map(|id| {
        row_button(
            include_bytes!("../assets/icons/close.svg"),
            t!("song_menu.remove_from_playlist"),
            move || {
                Message::Playlist(playlists::Event::Remove {
                    id: id.to_string(),
                    song_id: track.id.clone(),
                    entry: track.entry.clone(),
                })
            },
        )
    });

    let cover = picture(track.cover_url.as_deref(), 44.0, false, shared);
    let buttons = row![add, save].push(take_out);
    let row = button(
        row![cover, details, right, buttons]
            .spacing(12)
            .align_y(Center),
    )
    // The list is copied only when the row is clicked: views are rebuilt often, and a copy
    // per row would copy a long playlist once per song on every rebuild.
    .on_press_with(move || match &shown {
        Some((order, place)) => Message::PlayQueue(in_order(tracks, order), *place),
        None => Message::PlayQueue(tracks.to_vec(), index),
    })
    .width(Fill)
    .height(SONG_ROW_HEIGHT)
    .padding([6, 8])
    .style(move |_, status| theme::flat_button(status, is_playing));
    // A right click opens the song's menu.
    crate::context_area::ContextArea::new(row, move |at| {
        Message::SongMenu(crate::song_menu::Event::Open {
            track: track.clone(),
            place: crate::song_menu::Place::List {
                playlist: in_playlist.map(str::to_string),
            },
            at,
        })
    })
    .into()
}

/// A small icon button at the end of a song row, named by `label` under the pointer; its
/// message is made only when pressed.
fn row_button<'a>(
    icon: &'static [u8],
    label: std::borrow::Cow<'static, str>,
    message: impl Fn() -> Message + 'a,
) -> Element<'a, Message> {
    let button = button(theme::icon(icon, theme::text_secondary(), 16.0))
        .on_press_with(message)
        .padding(6)
        .style(|_, status| theme::flat_button(status, false));
    theme::tip(button, label, iced::widget::tooltip::Position::Left)
}

/// A horizontal row of cards.
pub fn shelf<'a>(tiles: &'a [Tile], shared: Shared<'a>) -> Element<'a, Message> {
    let cards = Row::with_children(tiles.iter().map(|tile| card(tile, shared))).spacing(16);
    let scrollbar = scrollable::Scrollbar::new().spacing(10);
    scrollable(cards)
        .direction(scrollable::Direction::Horizontal(scrollbar))
        .into()
}

/// Cards in rows that wrap.
pub fn card_grid<'a>(tiles: &'a [Tile], shared: Shared<'a>) -> Element<'a, Message> {
    if tiles.is_empty() {
        return note(t!("search.nothing_found"));
    }
    wrapping(tiles.iter().map(|tile| card(tile, shared)))
}

/// Cards in as many columns as fit, so none is cut off when the window or the side panels
/// leave less room.
fn wrapping<'a>(cards: impl Iterator<Item = Element<'a, Message>>) -> Element<'a, Message> {
    Row::with_children(cards)
        .spacing(16)
        .wrap()
        .vertical_spacing(20)
        .into()
}

fn card<'a>(tile: &'a Tile, shared: Shared<'a>) -> Element<'a, Message> {
    let round = tile.kind == TileKind::Artist;
    card_parts(
        &tile.id,
        tile.image_url.as_deref(),
        &tile.title,
        tile.subtitle.clone(),
        round,
        Message::OpenTile(tile.clone()),
        shared,
    )
}

fn card_parts<'a>(
    id: &str,
    image_url: Option<&str>,
    title: &'a str,
    subtitle: String,
    round: bool,
    on_press: Message,
    shared: Shared<'a>,
) -> Element<'a, Message> {
    let content = column![
        cover_picture(id, image_url, CARD_SIZE, round, shared),
        space().height(6),
        text(title)
            .size(13)
            .wrapping(iced::widget::text::Wrapping::None),
        text(subtitle)
            .size(12)
            .color(theme::text_secondary())
            .wrapping(iced::widget::text::Wrapping::None),
    ]
    .width(CARD_SIZE)
    .clip(true);

    button(content)
        .on_press(on_press)
        .padding(6)
        .style(|_, status| theme::flat_button(status, false))
        .into()
}

/// Downloaded collections as cards that open without a connection.
pub fn offline_grid<'a>(collections: &'a [Collection], shared: Shared<'a>) -> Element<'a, Message> {
    if collections.is_empty() {
        return note(t!("search.nothing_downloaded"));
    }
    wrapping(collections.iter().map(|collection| {
        card_parts(
            &collection.id,
            collection.image_url.as_deref(),
            &collection.title,
            t!("search.song_count", count = collection.tracks.len()).into_owned(),
            collection.kind == TileKind::Artist,
            Message::Downloads(crate::offline::Event::Open(collection.id.clone())),
            shared,
        )
    }))
}

/// An image from the network, or a placeholder until it arrives. Round for artists.
pub fn picture<'a>(
    url: Option<&str>,
    size: f32,
    round: bool,
    shared: Shared<'a>,
) -> Element<'a, Message> {
    let radius = if round { size / 2.0 } else { 5.0 };
    match url.and_then(|url| shared.images.get(url)) {
        Some(handle) => image(handle.clone())
            .width(size)
            .height(size)
            .content_fit(iced::ContentFit::Cover)
            .border_radius(radius)
            .into(),
        None => container(space())
            .width(size)
            .height(size)
            .style(move |_| theme::panel(theme::hero()).border(border::rounded(radius)))
            .into(),
    }
}

/// A playlist's (or album's) picture: the cover the user picked for `id`, if any, or the one at
/// `url`.
pub fn cover_picture<'a>(
    id: &str,
    url: Option<&str>,
    size: f32,
    round: bool,
    shared: Shared<'a>,
) -> Element<'a, Message> {
    match shared.covers.get(crate::playlists::edit::bare_id(id)) {
        Some(cover) => image(cover.clone())
            .width(size)
            .height(size)
            .content_fit(iced::ContentFit::Cover)
            .border_radius(5.0)
            .into(),
        None => picture(url, size, round, shared),
    }
}

fn heading<'a>(label: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    text(label).size(26).font(bold()).into()
}

fn note<'a>(message: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    text(message).color(theme::text_secondary()).into()
}

fn bold() -> Font {
    Font {
        weight: Weight::Bold,
        ..theme::INTER
    }
}

/// "Artist · Album", or just the artist when the album is unknown.
pub fn subtitle(track: &SearchTrack) -> String {
    if track.album.is_empty() {
        track.artist.clone()
    } else {
        format!("{} \u{b7} {}", track.artist, track.album)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(album: &str) -> SearchTrack {
        SearchTrack {
            artists: Vec::new(),
            id: "id".to_string(),
            title: "Title".to_string(),
            artist: "Artist".to_string(),
            album: album.to_string(),
            duration: 200,
            cover_url: None,
            entry: None,
        }
    }

    #[test]
    fn subtitle_includes_the_album_when_known() {
        assert_eq!(subtitle(&track("Album")), "Artist \u{b7} Album");
        assert_eq!(subtitle(&track("")), "Artist");
    }
}
