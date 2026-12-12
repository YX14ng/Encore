//! Going to sidebar entries, showing the library once it loads, and an album or playlist as its
//! pages of songs arrive.

use crate::effect::Effect;

use crate::library::{Account, LibraryData, Shelf};
use crate::sidebar::NavItem;

use crate::youtube::{MoreTracks, Opened, SearchTrack};
use crate::{App, Screen, library};

impl App {
    /// Highlights a sidebar entry and shows its screen.
    pub(crate) fn select(&mut self, item: NavItem) -> Effect {
        if item == NavItem::NewPlaylist {
            return self.playlist_event(crate::playlists::Event::OpenNew);
        }
        self.sidebar.selected = item;
        self.forget_places();
        self.screen = match item {
            NavItem::History => Screen::Library(Shelf::History),
            NavItem::Songs => Screen::Library(Shelf::Songs),
            NavItem::LikedMusic => Screen::Library(Shelf::Liked),
            NavItem::Albums => Screen::Library(Shelf::Albums),
            NavItem::Artists => Screen::Library(Shelf::Artists),
            NavItem::Subscriptions => Screen::Library(Shelf::Subscriptions),
            NavItem::Podcasts => Screen::Library(Shelf::Podcasts),
            NavItem::Radio => Screen::Library(Shelf::Mixes),
            NavItem::Downloads => Screen::Library(Shelf::Downloads),
            NavItem::Account => Screen::Account,
            NavItem::Explore => return self.open_explore(),
            NavItem::Playlist(index) => {
                if let Account::SignedIn(data) = &self.account
                    && let Some(playlist) = data.playlists.get(index).cloned()
                {
                    self.screen = Screen::Collection;
                    return self.online.open(playlist);
                }
                Screen::Home
            }
            _ => Screen::Home,
        };
        if let Screen::Library(_) = self.screen {
            // A library screen opens at its top, with the images it shows first.
            self.shelf_scroll = crate::virtual_list::Scroll::default();
            return Effect::batch([
                Effect::ScrollToTop(crate::effect::ScrollId::Shelf),
                self.fetch_shelf_images(),
            ]);
        }
        Effect::none()
    }

    /// Downloads the images the library screen that is open shows now.
    pub(crate) fn fetch_shelf_images(&mut self) -> Effect {
        match (&self.screen, &self.account) {
            (Screen::Library(shelf), Account::SignedIn(data)) => {
                let order = self.song_order.order();
                let width = self.center_width();
                let urls =
                    data.shelf_image_urls(*shelf, self.shelf_scroll, width, order.as_deref());
                self.online.fetch_images(urls)
            }
            _ => Effect::none(),
        }
    }

    /// Shows the library after signing in or restoring a session, saves it for the next start
    /// and downloads its images. A failed sign-in shows the error.
    pub(crate) fn library_loaded(&mut self, result: Result<LibraryData, String>) -> Effect {
        match result {
            Ok(data) => {
                library::save_cache(&data);
                let images = self.online.fetch_images(data.home_image_urls());
                self.account = Account::SignedIn(Box::new(data));
                Effect::batch([images, self.fetch_shelf_images()])
            }
            Err(error) => {
                self.account = Account::Failed(error);
                Effect::none()
            }
        }
    }

    /// The first page of the album or playlist being opened, or why it did not load; the next
    /// page is asked for at once.
    pub(super) fn collection_loaded(&mut self, opened: Result<Opened, String>) -> Effect {
        match opened {
            Ok(opened) => {
                let shown = self.online.collection_loaded(Ok(opened.collection));
                let more = opened
                    .more
                    .map_or_else(Effect::none, |more| self.online.load_more(more));
                Effect::batch([shown, more])
            }
            Err(error) => self.online.collection_loaded(Err(error)),
        }
    }

    /// One more page of playlist `id`, and the page after it if there is one.
    pub(super) fn more_tracks(
        &mut self,
        id: &str,
        tracks: Vec<SearchTrack>,
        more: Option<MoreTracks>,
    ) -> Effect {
        // Pages of a playlist that was left are dropped, and stop coming.
        if self.online.more_tracks_loaded(id, tracks)
            && let Some(more) = more
        {
            let next = self.online.load_more(more);
            return Effect::batch([next, self.fetch_covers_in_sight()]);
        }
        self.fetch_covers_in_sight()
    }
}
