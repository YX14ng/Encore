//! The signed-in user's library: history, saved songs, liked songs, albums, artists and
//! playlists. Also the account screen where the user signs in or out.

use serde::{Deserialize, Serialize};

use crate::profile::Profile;
use crate::search::{self};
use crate::virtual_list::Scroll;
use crate::youtube::{SearchTrack, Tile};

/// Everything the library screens show. Saved to disk so the next start shows it at once.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryData {
    /// Who is signed in.
    pub profile: Option<Profile>,
    pub history: Vec<SearchTrack>,
    /// Radios built from the history, for the home screen.
    pub mixes: Vec<Tile>,
    pub songs: Vec<SearchTrack>,
    pub liked: Vec<SearchTrack>,
    pub albums: Vec<Tile>,
    /// The artists the user subscribed to.
    pub artists: Vec<Tile>,
    pub playlists: Vec<Tile>,
    /// The artists of the songs in the library.
    #[serde(default)]
    pub library_artists: Vec<Tile>,
    /// The mixes YouTube Music makes for the user ("Mixed for you").
    #[serde(default)]
    pub made_for_you: Vec<Tile>,
    /// Saved podcasts and "Episodes for later".
    #[serde(default)]
    pub podcasts: Vec<Tile>,
    /// The ids of the playlists the user made, which songs can be added to.
    #[serde(default)]
    pub own_playlists: Vec<String>,
}

impl LibraryData {
    /// Whether playlist `id` is one the user made.
    pub fn is_own(&self, id: &str) -> bool {
        let id = crate::playlists::edit::bare_id(id);
        self.own_playlists.iter().any(|own| own == id)
    }

    /// The images the home screen and the sidebar show: the latest songs, the shelves of
    /// cards and the profile photo. The library screens ask for theirs when opened
    /// (`shelf_image_urls`), so a large library does not download thousands at start.
    pub fn home_image_urls(&self) -> Vec<String> {
        let tracks = self.history.iter().take(crate::home::RECENT_SONGS);
        let tiles = self.mixes.iter().chain(&self.playlists).chain(&self.albums);
        tracks
            .filter_map(|track| track.cover_url.clone())
            .chain(tiles.filter_map(|tile| tile.image_url.clone()))
            .chain(
                self.profile
                    .iter()
                    .filter_map(|profile| profile.photo_url.clone()),
            )
            .collect()
    }

    /// The songs of a library screen that is a list of songs.
    /// Whether library screen `shelf` has nothing to show. Radio & mixes and the downloads say
    /// so in their own words.
    pub fn shelf_is_empty(&self, shelf: Shelf) -> bool {
        match shelf {
            Shelf::History | Shelf::Songs | Shelf::Liked => self
                .shelf_tracks(shelf)
                .is_none_or(<[SearchTrack]>::is_empty),
            Shelf::Albums => self.albums.is_empty(),
            Shelf::Artists => self.library_artists.is_empty() && self.artists.is_empty(),
            Shelf::Subscriptions => self.artists.is_empty(),
            Shelf::Podcasts => self.podcasts.is_empty(),
            Shelf::Mixes | Shelf::Downloads => false,
        }
    }

    pub fn shelf_tracks(&self, shelf: Shelf) -> Option<&[SearchTrack]> {
        match shelf {
            Shelf::History => Some(&self.history),
            Shelf::Songs => Some(&self.songs),
            Shelf::Liked => Some(&self.liked),
            _ => None,
        }
    }

    /// The images of library screen `shelf`, `width` wide, when scrolled to `scroll`: the
    /// covers of the songs or the cards in sight.
    /// `order` is the songs' order on screen (a search or another order), if not as they are.
    pub fn shelf_image_urls(
        &self,
        shelf: Shelf,
        scroll: Scroll,
        width: f32,
        order: Option<&[usize]>,
    ) -> Vec<String> {
        if let Some(tracks) = self.shelf_tracks(shelf) {
            let shown = order.map_or(tracks.len(), <[usize]>::len);
            let rows = shelf_rows_in_sight(scroll, shown);
            let songs: Vec<usize> = match order {
                Some(order) => order[rows].to_vec(),
                None => rows.collect(),
            };
            return songs
                .into_iter()
                .filter_map(|song| tracks.get(song)?.cover_url.clone())
                .collect();
        }
        if let Some(tiles) = self.shelf_tiles(shelf) {
            let cards = crate::card_grid::in_sight(scroll, SHELF_GRID_TOP, width, tiles.len());
            return tiles[cards]
                .iter()
                .filter_map(|tile| tile.image_url.clone())
                .collect();
        }
        if shelf == Shelf::Mixes {
            return self
                .made_for_you
                .iter()
                .chain(&self.mixes)
                .filter_map(|tile| tile.image_url.clone())
                .collect();
        }
        Vec::new()
    }

    /// The cards of library screen `shelf`, if it is a grid of them. Radio & mixes has two
    /// short grids of its own.
    pub fn shelf_tiles(&self, shelf: Shelf) -> Option<&[Tile]> {
        match shelf {
            Shelf::Albums => Some(&self.albums),
            // A library saved before Encore read its artists has only the subscriptions.
            Shelf::Artists if self.library_artists.is_empty() => Some(&self.artists),
            Shelf::Artists => Some(&self.library_artists),
            Shelf::Subscriptions => Some(&self.artists),
            Shelf::Podcasts => Some(&self.podcasts),
            _ => None,
        }
    }
}

/// The scrollable of the library screens, scrolled back to the top when another opens.
pub const SHELF_SCROLL_ID: &str = "shelf";
/// Where a library screen's song list starts in its scrollable: the padding, the heading, the
/// Play and Shuffle buttons, the search and order bar and the spaces between them (see
/// `virtual_list`).
const SHELF_LIST_TOP: f32 = 28.0 + 40.0 + 18.0 + 36.0 + 18.0 + 38.0 + 18.0;
/// Where a library screen's grid of cards starts: the padding, the heading and the space under
/// it.
pub(crate) const SHELF_GRID_TOP: f32 = 28.0 + 40.0 + 18.0;

/// The songs of a library list in sight when scrolled to `scroll`.
pub fn shelf_rows_in_sight(scroll: Scroll, count: usize) -> std::ops::Range<usize> {
    search::song_rows_in_sight(scroll, SHELF_LIST_TOP, count)
}

/// Where the account is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Account {
    /// Checking a saved session at startup.
    Checking,
    SignedOut,
    SigningIn,
    /// Waiting for the user to sign in in Encore's sign-in window.
    Waiting,
    SignedIn(Box<LibraryData>),
    Failed(String),
}

/// The library screens reachable from the sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shelf {
    History,
    Songs,
    Liked,
    Albums,
    Artists,
    Subscriptions,
    Podcasts,
    Mixes,
    Downloads,
}

mod load;
mod view;

pub use load::{
    RestoreError, clear_cache, load_cache, restore, save_cache, sign_in, sign_in_with_browser,
    sign_in_with_cookie, sign_out,
};
pub use view::{account_view, shelf_view};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::youtube::TileKind;

    #[test]
    fn a_long_grid_only_asks_for_the_images_in_sight() {
        let albums: Vec<Tile> = (0..1000)
            .map(|n| Tile {
                id: format!("a{n}"),
                kind: TileKind::Album,
                title: format!("Album {n}"),
                subtitle: String::new(),
                image_url: Some(format!("cover{n}")),
            })
            .collect();
        let data = LibraryData {
            albums,
            ..LibraryData::default()
        };
        let urls = data.shelf_image_urls(Shelf::Albums, Scroll::default(), 1000.0, None);
        assert!(!urls.is_empty());
        assert!(urls.len() < 200, "{} images", urls.len());
        assert_eq!(urls[0], "cover0");
    }
}
