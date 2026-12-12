//! The library screens and the account screen.

use iced::widget::{Row, column, scrollable, text, text_input};
use iced::{Element, Fill, border};
use rust_i18n::t;

use crate::account::BROWSERS;
use crate::search::{self, Shared};
use crate::virtual_list::Scroll;
use crate::{Message, theme};

use super::{Account, LibraryData, SHELF_GRID_TOP, SHELF_SCROLL_ID, Shelf, shelf_rows_in_sight};

/// A library screen: a list of songs or a grid of cards.
pub fn shelf_view<'a>(
    shelf: Shelf,
    account: &'a Account,
    downloads: &'a crate::offline::Offline,
    shared: Shared<'a>,
    scroll: Scroll,
    width: f32,
    songs: &'a crate::song_order::SongOrder,
) -> Element<'a, Message> {
    let title = match shelf {
        Shelf::History => t!("library.history"),
        Shelf::Songs => t!("library.songs"),
        Shelf::Liked => t!("library.liked"),
        Shelf::Albums => t!("library.albums"),
        Shelf::Artists => t!("library.artists"),
        Shelf::Subscriptions => t!("library.subscriptions"),
        Shelf::Podcasts => t!("library.podcasts"),
        Shelf::Mixes => t!("library.mixes"),
        Shelf::Downloads => t!("library.downloads"),
    };

    let body: Element<'a, Message> = match account {
        // Downloads work signed in or not, and without a connection.
        _ if shelf == Shelf::Downloads => search::offline_grid(downloads, shared),
        Account::SignedIn(data) if data.shelf_is_empty(shelf) => {
            theme::note(empty_shelf(shelf)).into()
        }
        Account::SignedIn(data) => match shelf {
            Shelf::History | Shelf::Songs | Shelf::Liked => {
                let tracks = data.shelf_tracks(shelf).unwrap_or_default();
                let shown = songs.shown(tracks.len());
                let list: Element<'a, Message> = if !tracks.is_empty() && shown == 0 {
                    theme::note(t!("songs.no_match")).into()
                } else {
                    let rows = shelf_rows_in_sight(scroll, shown);
                    search::long_track_list(tracks, songs.order(), None, rows, shared)
                };
                column![
                    crate::collection::play_buttons(tracks, songs.order()),
                    crate::song_order::toolbar(songs, tracks.len()),
                    list
                ]
                .spacing(18)
                .into()
            }
            Shelf::Albums | Shelf::Artists | Shelf::Subscriptions | Shelf::Podcasts => {
                let tiles = data.shelf_tiles(shelf).unwrap_or_default();
                crate::card_grid::view(tiles.len(), scroll, SHELF_GRID_TOP, width, |card| {
                    search::card(&tiles[card], shared)
                })
            }
            Shelf::Mixes => mixes(data, shared),
            Shelf::Downloads => search::offline_grid(downloads, shared),
        },
        Account::Checking | Account::SigningIn | Account::Waiting => {
            theme::note(t!("library.loading")).into()
        }
        Account::SignedOut | Account::Failed(_) => column![
            theme::note(t!("library.signed_out")),
            crate::buttons::accent(
                t!("library.sign_in"),
                Message::Account(crate::account::Event::Open)
            ),
        ]
        .spacing(12)
        .into(),
    };

    scrollable(
        column![theme::heading(title, 26.0), body]
            .spacing(18)
            .padding([28, 32]),
    )
    .id(SHELF_SCROLL_ID)
    .on_scroll(|viewport| {
        Message::ShelfScrolled(Scroll {
            offset: viewport.absolute_offset().y,
            height: viewport.bounds().height,
        })
    })
    .height(Fill)
    .into()
}

/// The account screen: sign in through the default browser, pick another browser, import a
/// cookies file, or sign out.
pub fn account_view<'a>(
    account: &'a Account,
    session: Vec<String>,
    cookie_path: &'a str,
    photo: Option<crate::picture::Picture>,
) -> Element<'a, Message> {
    let mut content = column![theme::heading(t!("library.account_title"), 26.0)]
        .spacing(18)
        .padding([28, 32])
        .max_width(720);

    match account {
        Account::SignedIn(data) => {
            if let Some(profile) = &data.profile {
                let photo: Element<'a, Message> = match &photo {
                    Some(handle) => iced::widget::image(handle.clone())
                        .width(96)
                        .height(96)
                        .border_radius(48)
                        .into(),
                    None => iced::widget::container(iced::widget::space())
                        .width(96)
                        .height(96)
                        .style(|_| theme::panel(theme::hero()).border(border::rounded(48)))
                        .into(),
                };
                let names = column![text(&profile.name).size(22).font(theme::BOLD)]
                    .push(
                        profile
                            .handle
                            .as_deref()
                            .map(|handle| text(handle).color(theme::text_secondary())),
                    )
                    .spacing(4);
                content = content.push(
                    iced::widget::row![photo, names]
                        .spacing(20)
                        .align_y(iced::Center),
                );
            }
            content = content.push(theme::note(t!("library.signed_in_note")));
            for line in session {
                content = content.push(theme::note(line));
            }
            content = content.push(crate::buttons::accent(
                t!("library.sign_out"),
                Message::Account(crate::account::Event::SignOut),
            ));
        }
        Account::Checking | Account::SigningIn => {
            content = content.push(theme::note(t!("library.signing_in")));
        }
        Account::Waiting => {
            content = content.push(theme::note(t!("library.waiting")));
        }
        Account::SignedOut | Account::Failed(_) => {
            if let Account::Failed(error) = account {
                content = content.push(theme::error(t!("library.sign_in_failed", error = error)));
            }
            content = content
                .push(theme::note(t!("library.sign_in_window_note")))
                .push(crate::buttons::accent(
                    t!("library.sign_in"),
                    Message::Account(crate::account::Event::OpenWindow),
                ));
            content = other_sign_ins(content, cookie_path, crate::platform::in_flatpak());
        }
    }

    content.into()
}

/// A browser's session and a cookies.txt, after the sign-in window. A Flatpak sees neither
/// the browsers' folders nor a typed path, so it only offers the file picker, which hands it the
/// one file chosen.
fn other_sign_ins<'a>(
    content: iced::widget::Column<'a, Message>,
    cookie_path: &'a str,
    in_flatpak: bool,
) -> iced::widget::Column<'a, Message> {
    use crate::account::Event;
    let pick = crate::buttons::outlined(
        t!("library.choose_file"),
        Message::Account(Event::PickCookies),
    );
    if in_flatpak {
        return content
            .push(theme::note(t!("library.cookies_note")))
            .push(pick);
    }
    let browsers = BROWSERS.iter().map(|&(browser, name)| {
        crate::buttons::outlined(name, Message::Account(Event::SignInWith(browser)))
    });
    content
        .push(theme::note(t!("library.browser_note")))
        .push(Row::with_children(browsers).spacing(8))
        .push(theme::note(t!("library.cookies_note")))
        .push(
            iced::widget::row![
                text_input("~/Downloads/cookies.txt", cookie_path)
                    .on_input(|path| Message::Account(Event::CookiePathChanged(path)))
                    .on_submit(Message::Account(Event::ImportCookies))
                    .padding([8, 12]),
                pick,
                crate::buttons::accent(
                    t!("library.import"),
                    Message::Account(Event::ImportCookies)
                ),
            ]
            .spacing(8),
        )
}

/// What an empty library screen says: what would be there.
fn empty_shelf(shelf: Shelf) -> std::borrow::Cow<'static, str> {
    match shelf {
        Shelf::History => t!("library.empty_history"),
        Shelf::Songs => t!("library.empty_songs"),
        Shelf::Liked => t!("library.empty_liked"),
        Shelf::Albums => t!("library.empty_albums"),
        Shelf::Artists => t!("library.empty_artists"),
        Shelf::Subscriptions => t!("library.empty_subscriptions"),
        Shelf::Podcasts => t!("library.empty_podcasts"),
        Shelf::Mixes => t!("library.no_mixes"),
        Shelf::Downloads => t!("search.nothing_downloaded"),
    }
}

/// "Radio & mixes": the mixes YouTube Music makes for the user, then radios from the history.
fn mixes<'a>(data: &'a LibraryData, shared: Shared<'a>) -> Element<'a, Message> {
    let mut sections = column![].spacing(28);
    for (key, tiles) in [
        ("library.mixed_for_you", &data.made_for_you),
        ("library.from_history", &data.mixes),
    ] {
        if !tiles.is_empty() {
            let title = theme::heading(t!(key), theme::SECTION_SIZE);
            sections = sections.push(column![title, search::card_grid(tiles, shared)].spacing(12));
        }
    }
    if data.made_for_you.is_empty() && data.mixes.is_empty() {
        return theme::note(t!("library.no_mixes")).into();
    }
    sections.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::youtube::SearchTrack;

    #[test]
    fn an_empty_shelf_says_what_would_be_there() {
        let mut data = LibraryData::default();
        for shelf in [Shelf::History, Shelf::Liked, Shelf::Albums, Shelf::Artists] {
            assert!(data.shelf_is_empty(shelf));
            assert_ne!(empty_shelf(shelf), t!("search.nothing_found"));
        }
        assert!(!data.shelf_is_empty(Shelf::Mixes), "it says so itself");
        data.liked.push(song("a", "x"));
        assert!(!data.shelf_is_empty(Shelf::Liked));
    }

    fn song(id: &str, artist: &str) -> SearchTrack {
        SearchTrack {
            artists: Vec::new(),
            id: id.to_string(),
            title: format!("Song {id}"),
            artist: artist.to_string(),
            album: String::new(),
            duration: 0,
            cover_url: None,
            entry: None,
        }
    }
}
