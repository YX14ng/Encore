//! Opening albums, playlists and artists, their pages of songs, and changes to the playlist on
//! screen.

use crate::effect::Effect;
use rust_i18n::t;

use crate::Message;
use crate::search::{Shared, Status};
use crate::youtube::{self, Collection, SearchTrack, Tile};

use super::Online;

impl Online {
    /// Opens an album, artist or playlist.
    pub fn open(&mut self, tile: Tile) -> Effect {
        let Some(client) = self.client.clone() else {
            self.collection_status = Status::Failed(t!("online.client_not_started").into_owned());
            return Effect::none();
        };
        self.leave_collection();
        self.play_when_loaded = false;
        self.opening = None;
        self.opened_from = Some(tile.clone());
        // Opened lately: shown as it was left at once, then replaced by a fresh copy.
        if let Some(kept) = self.recent.get(&tile.id).cloned() {
            return Effect::batch([
                self.collection_loaded(Ok(kept)),
                Effect::perform(
                    youtube::open_whole(client, tile),
                    Message::CollectionRefreshed,
                ),
                to_top(),
            ]);
        }
        self.collection_status = Status::Loading;
        let id = tile.id.clone();
        self.opening = Some(id.clone());
        Effect::batch([
            Effect::perform(youtube::open(client, tile), move |opened| {
                Message::CollectionLoaded(id.clone(), opened)
            }),
            to_top(),
        ])
    }

    /// Opens a collection and plays it from the start once it is there.
    pub fn open_and_play(&mut self, tile: Tile) -> Effect {
        let opened = self.open(tile);
        match &self.collection {
            Some(collection) if self.collection_status == Status::Done => {
                let tracks = collection.tracks.clone();
                Effect::batch([opened, self.play_queue(tracks, 0)])
            }
            _ => {
                self.play_when_loaded = true;
                opened
            }
        }
    }

    /// Keeps the open collection, as it is now, for when it is opened again.
    pub(super) fn leave_collection(&mut self) {
        if let Some(collection) = self.collection.take() {
            self.recent.keep(collection);
        }
    }

    /// Whether the answer about collection `id` is the one awaited: it was the last opened.
    /// Taking it means a second answer about it is not.
    pub fn take_opening(&mut self, id: &str) -> bool {
        let awaited = self.opening.as_deref() == Some(id);
        if awaited {
            self.opening = None;
        }
        awaited
    }

    /// A fresh copy of a collection that was shown from `recent`: it replaces the shown one if
    /// that is still open.
    pub fn collection_refreshed(&mut self, fresh: Collection) -> Effect {
        match &mut self.collection {
            Some(shown) if shown.id == fresh.id => {
                if *shown != fresh {
                    *shown = fresh;
                }
                Effect::none()
            }
            _ => Effect::none(),
        }
    }

    /// Shows a collection that is already known (a download), without asking YouTube.
    pub fn show_collection(&mut self, collection: Collection) -> Effect {
        Effect::batch([self.show_collection_in_place(collection), to_top()])
    }

    /// Shows a collection that is already loaded, leaving the list where it is scrolled to:
    /// the same collection again after a change, or one Back or Forward goes to, which the app
    /// scrolls to where it was left.
    pub fn show_collection_in_place(&mut self, collection: Collection) -> Effect {
        self.leave_collection();
        self.play_when_loaded = false;
        self.opening = None;
        self.opened_from = None;
        self.collection_loaded(Ok(collection))
    }

    /// Shows an opened collection and downloads its images.
    pub fn collection_loaded(&mut self, result: Result<Collection, String>) -> Effect {
        match result {
            Ok(collection) => {
                self.collection_status = Status::Done;
                // The songs' covers come as the list is scrolled (`fetch_collection_covers`):
                // a long playlist has hundreds, and each one that arrives redraws the screen.
                let urls = collection
                    .image_url
                    .iter()
                    .cloned()
                    .chain(collection.artist.iter().flat_map(|page| page.image_urls()))
                    .collect();
                // The songs are copied only to play them right away.
                let play = std::mem::take(&mut self.play_when_loaded)
                    .then(|| collection.tracks.clone())
                    .filter(|tracks| !tracks.is_empty());
                let count = collection.tracks.len();
                self.collection = Some(collection);
                // A collection opens at its top: the covers of the first songs come now.
                let first_rows =
                    crate::collection::rows_in_sight(crate::virtual_list::Scroll::default(), count);
                let images = Effect::batch([
                    self.fetch_images(urls),
                    self.fetch_collection_covers(first_rows),
                ]);
                if let Some(tracks) = play {
                    return Effect::batch([images, self.play_queue(tracks, 0)]);
                }
                images
            }
            Err(error) => {
                self.collection_status = Status::Failed(error);
                Effect::none()
            }
        }
    }

    /// Asks YouTube for the next page of the open playlist.
    pub fn load_more(&self, more: youtube::MoreTracks) -> Effect {
        match &self.client {
            Some(client) => {
                let id = more.collection_id.clone();
                Effect::perform(youtube::more_tracks(client.clone(), more), move |page| {
                    Message::MoreTracks(id.clone(), page)
                })
            }
            None => Effect::none(),
        }
    }

    /// Adds a page of songs to playlist `id`, on screen and in the queue if it plays. Returns
    /// `false` if the playlist is neither open nor playing, so its other pages are not needed.
    pub fn more_tracks_loaded(&mut self, id: &str, tracks: Vec<SearchTrack>) -> bool {
        let playing = self.queue.is_from(id);
        if playing {
            self.queue
                .extend(tracks.clone(), self.shuffle, &mut self.rng);
        }
        match &mut self.collection {
            Some(collection) if collection.id == id => {
                collection.tracks.extend(tracks);
                true
            }
            _ => playing,
        }
    }

    /// Downloads the covers of the open collection's songs in `rows`.
    pub fn fetch_collection_covers(&mut self, rows: impl IntoIterator<Item = usize>) -> Effect {
        let urls = match &self.collection {
            Some(collection) => rows
                .into_iter()
                .filter_map(|row| collection.tracks.get(row)?.cover_url.clone())
                .collect(),
            None => Vec::new(),
        };
        self.fetch_images(urls)
    }

    /// Sets or (with `None`) forgets the cover the user picked for playlist `id`.
    pub fn set_cover(&mut self, id: String, cover: Option<crate::picture::Picture>) {
        match cover {
            Some(cover) => self.covers.insert(id, cover),
            None => self.covers.remove(&id),
        };
    }

    /// Shows `song` at the end of playlist `id`, if it is the open collection.
    pub fn song_added(&mut self, id: &str, song: SearchTrack) {
        if let Some(collection) = self.open_playlist(id)
            && !collection.tracks.iter().any(|track| track.id == song.id)
        {
            collection.tracks.push(song);
        }
    }

    /// Takes song `song_id` out of playlist `id`, if it is the open collection.
    pub fn song_removed(&mut self, id: &str, song_id: &str) {
        if let Some(collection) = self.open_playlist(id) {
            collection.tracks.retain(|track| track.id != song_id);
        }
    }

    pub(super) fn open_playlist(&mut self, id: &str) -> Option<&mut Collection> {
        let bare = crate::playlists::edit::bare_id;
        self.collection
            .as_mut()
            .filter(|collection| bare(&collection.id) == bare(id))
    }

    /// What the collection screen draws.
    /// The songs of collection `id` as last loaded (open now or opened lately), if known.
    pub fn known_tracks(&self, id: &str) -> Option<&[SearchTrack]> {
        self.collection
            .as_ref()
            .filter(|collection| collection.id == id)
            .or_else(|| self.recent.get(id))
            .map(|collection| collection.tracks.as_slice())
    }

    /// The card the collection screen was opened from last, if it was opened from one.
    pub fn opened_from(&self) -> Option<&Tile> {
        self.opened_from.as_ref()
    }

    pub fn collection(&self) -> (Option<&Collection>, &Status, Shared<'_>) {
        (
            self.collection.as_ref(),
            &self.collection_status,
            self.shared(),
        )
    }
}

/// Scrolls the collection screen back to its top, for a collection that just opened.
fn to_top() -> Effect {
    Effect::ScrollToTop(crate::effect::ScrollId::Collection)
}
