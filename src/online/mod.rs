//! Everything that talks to YouTube Music: suggestions, searching, opening albums, artists and
//! playlists and downloading images. The audio player and its queue are in `playback`.

mod ahead;
mod passing;
mod playback;

pub use playback::Ready;
mod recent;
mod suggestions;

use std::collections::{HashMap, HashSet};

use crate::effect::Effect;
use rust_i18n::t;
use rustypipe::client::RustyPipe;

use crate::Message;
use crate::audio_settings::AudioSettings;
use crate::download;
use crate::mixer::Mixer;
use crate::queue::{Queue, Repeat};
use crate::search::{Filter, Results, Shared, Status};
use crate::silence::SongFile;
use crate::youtube::{self, Collection, SearchPage, SearchTrack, Tile, TopResult};
use suggestions::Suggestions;

/// What the audio player reports on each tick.
pub enum Poll {
    /// Seconds into the song.
    Position(u32),
    /// The song ended.
    Finished,
    /// Nothing to report yet (still opening the file).
    Waiting,
    /// mpv gave up on the file without playing it (it went idle with no position).
    NotOpened,
}

/// How long an image whose download failed waits before it is asked for again.
const IMAGE_RETRY_AFTER: std::time::Duration = std::time::Duration::from_secs(30);

/// The online half of the app.
pub struct Online {
    client: Option<RustyPipe>,
    mixer: Option<Mixer>,
    pub query: String,
    suggestions: Suggestions,
    status: Status,
    page: SearchPage,
    filter: Filter,
    collection: Option<Collection>,
    collection_status: Status,
    /// Collections opened lately, shown at once when opened again.
    recent: recent::Recent,
    /// Play the opened collection as soon as it loads (the top result's Play button).
    play_when_loaded: bool,
    /// The collection asked for last; an answer about another one, opened before it, is late.
    opening: Option<String>,
    /// The card the collection screen was opened from last, to open it again from Back or
    /// Forward if it was left before it loaded.
    opened_from: Option<Tile>,
    /// Counts searches, so the answer to one typed before the last is dropped.
    searches: u64,
    /// What the results on screen were searched for: the search box may say something else
    /// by now.
    searched: String,
    /// The images downloaded, ready to draw: their files in the disk cache (read when drawn), or
    /// their bytes when a file could not be written. `download::cached_image` reads the files
    /// for the few uses that need the bytes.
    images: HashMap<String, crate::picture::Picture>,
    requested_images: HashSet<String>,
    /// Images whose download failed, and when each may be asked for again. Without the wait
    /// a cover that fails would be asked for again with every message, for ever.
    failed_images: HashMap<String, std::time::Instant>,
    /// The large cover of the song playing, asked for once it starts. Only this one is kept
    /// large; the previous song's is dropped.
    large_cover: Option<String>,
    queue: Queue,
    /// Whether new queues start shuffled; mirrors the shuffle button.
    shuffle: bool,
    rng: fastrand::Rng,
    loading: Option<String>,
    /// The queue index of the song in `loading` and when its download started.
    loading_started: Option<(usize, std::time::Instant)>,
    /// The next song's audio once it is downloaded, ready to crossfade into.
    next_file: Option<(String, SongFile)>,
    /// Whether mpv reported a position for the current song; until then idle means "opening".
    heard: bool,
    /// When the current song was handed to mpv, until mpv reports a position for it.
    opening_since: Option<std::time::Instant>,
    /// Pause was pressed while the song to play was downloading: it starts paused.
    held: bool,
    /// The disliked songs passed over one after the other since a song last played.
    passed_over: std::collections::HashSet<String>,
    /// The song playing was to be passed over, but nothing came after it: it waits paused.
    waits_for_more: bool,
    error: Option<String>,
    /// The repeat mode, which decides the song that comes next.
    repeat: Repeat,
    /// The song queued in mpv to follow the current one without a gap.
    queued: Option<usize>,
    /// Whether similar songs are added when the queue runs out.
    autoplay: bool,
    /// Whether songs start and end where their music does.
    skip_silence: bool,
    /// How good the downloaded audio is.
    quality: download::Quality,
    /// Songs being downloaded ahead of time, so each is asked for once.
    warming: HashSet<String>,
    /// The file of the song that is playing, for the visualizer.
    playing_file: Option<std::path::PathBuf>,
    /// The song whose radio autoplay last asked for, so it is asked only once.
    radio_for: Option<String>,
    /// The covers the user picked for playlists, by playlist id.
    covers: HashMap<String, crate::picture::Picture>,
}

impl Online {
    /// Starts the YouTube client and mpv with `settings`. If either fails, searching or
    /// playing shows an error.
    pub fn new(settings: &AudioSettings) -> Self {
        Self {
            client: youtube::client().ok(),
            // Tests play nothing out loud; the ones about mpv make a muted one themselves.
            mixer: if cfg!(test) {
                None
            } else {
                Mixer::new(settings).ok()
            },
            query: String::new(),
            suggestions: Suggestions::default(),
            status: Status::Idle,
            page: SearchPage::default(),
            filter: Filter::All,
            collection: None,
            collection_status: Status::Idle,
            recent: recent::Recent::default(),
            play_when_loaded: false,
            opening: None,
            opened_from: None,
            searches: 0,
            searched: String::new(),
            images: HashMap::new(),
            requested_images: HashSet::new(),
            failed_images: HashMap::new(),
            large_cover: None,
            queue: Queue::default(),
            shuffle: settings.shuffle,
            rng: fastrand::Rng::new(),
            loading: None,
            loading_started: None,
            next_file: None,
            heard: false,
            opening_since: None,
            held: false,
            passed_over: std::collections::HashSet::new(),
            waits_for_more: false,
            error: None,
            repeat: settings.repeat,
            queued: None,
            autoplay: settings.autoplay,
            skip_silence: settings.skip_silence,
            quality: settings.quality,
            playing_file: None,
            warming: HashSet::new(),
            radio_for: None,
            covers: crate::playlists::covers::load(),
        }
    }

    /// The YouTube client, if it started.
    pub fn client(&self) -> Option<RustyPipe> {
        self.client.clone()
    }

    /// Images and playback state for the library screens.
    pub fn shared_view(&self) -> Shared<'_> {
        self.shared()
    }

    /// Updates the query and asks YouTube Music for suggestions.
    pub fn query_changed(&mut self, query: String) -> Effect {
        self.query = query;
        let request = self.suggestions.typed(&self.query);
        let typed = self.query.trim().to_string();
        let Some(client) = self.client.clone().filter(|_| !typed.is_empty()) else {
            self.suggestions.clear();
            return Effect::none();
        };
        Effect::perform(youtube::suggestions(client, typed), move |result| {
            Message::SuggestionsLoaded(request, result)
        })
    }

    /// Shows suggestions, unless the text changed since they were asked for.
    pub fn suggestions_loaded(&mut self, request: u64, result: Result<Vec<String>, String>) {
        self.suggestions.loaded(request, result.unwrap_or_default());
    }

    /// The suggestions under the search box.
    pub fn suggestions(&self) -> &[String] {
        self.suggestions.terms()
    }

    /// The suggestion picked with the arrows, if any.
    pub fn highlighted_suggestion(&self) -> Option<usize> {
        self.suggestions.highlighted()
    }

    /// ↑ or ↓ while suggestions show: picks the next one, putting it in the search box.
    /// Returns `false` with no suggestions, so the arrow does what it does elsewhere.
    pub fn step_suggestion(&mut self, step: i32) -> bool {
        match self.suggestions.step(step) {
            Some(shown) => {
                self.query = shown;
                true
            }
            None => false,
        }
    }

    /// The number of the latest request for suggestions, for tests to answer it.
    #[cfg(test)]
    pub fn suggestion_request(&self) -> u64 {
        self.suggestions.request()
    }

    /// Whether suggestions show under the search box.
    pub fn has_suggestions(&self) -> bool {
        !self.suggestions.terms().is_empty()
    }

    /// Takes the suggestions away: the user went elsewhere, or pressed Escape.
    pub fn dismiss_suggestions(&mut self) {
        self.suggestions.clear();
    }

    /// Runs a search for the current query.
    pub fn search(&mut self) -> Effect {
        self.suggestions.clear();
        let query = self.query.trim().to_string();
        if query.is_empty() {
            return Effect::none();
        }
        let Some(client) = self.client.clone() else {
            self.status = Status::Failed(t!("online.client_not_started").into_owned());
            return Effect::none();
        };
        self.status = Status::Loading;
        self.filter = Filter::All;
        self.page = SearchPage::default();
        self.searched = query.clone();
        self.searches += 1;
        let search = self.searches;
        Effect::perform(youtube::search_all(client, query), move |result| {
            Message::SearchFinished(search, result)
        })
    }

    /// Shows the results of search number `search` and starts downloading their images.
    pub fn search_finished(&mut self, search: u64, result: Result<SearchPage, String>) -> Effect {
        if search != self.searches {
            return Effect::none();
        }
        match result {
            Ok(page) => {
                self.status = Status::Done;
                self.page = page;
                let page = &self.page;
                let urls: Vec<String> = page
                    .top
                    .iter()
                    .filter_map(|top| match top {
                        TopResult::Track(track) => track.cover_url.clone(),
                        TopResult::Tile(tile) => tile.image_url.clone(),
                    })
                    .chain(
                        page.songs
                            .iter()
                            .chain(&page.videos)
                            .filter_map(|t| t.cover_url.clone()),
                    )
                    .chain(
                        page.albums
                            .iter()
                            .chain(&page.artists)
                            .chain(&page.playlists)
                            .filter_map(|tile| tile.image_url.clone()),
                    )
                    .collect();
                self.fetch_images(urls)
            }
            Err(error) => {
                self.status = Status::Failed(error);
                Effect::none()
            }
        }
    }

    /// Switches the chip filter.
    pub fn set_filter(&mut self, filter: Filter) {
        self.filter = filter;
    }

    /// Adds images that are already on disk (covers of downloads).
    pub fn seed_images(&mut self, images: Vec<(String, std::path::PathBuf)>) {
        // Read from the file when first drawn: starting up reads none of them.
        for (url, path) in images {
            self.images
                .insert(url.clone(), crate::picture::Picture::file(path));
            self.requested_images.insert(url);
        }
    }

    /// Downloads images again even if they were asked for before (their bytes went missing).
    pub fn refetch_images(&mut self, urls: Vec<String>) -> Effect {
        for url in &urls {
            self.requested_images.remove(url);
            self.failed_images.remove(url);
        }
        self.fetch_images(urls)
    }

    /// Downloads images that were not asked for yet. One that failed lately waits its turn.
    pub fn fetch_images(&mut self, urls: Vec<String>) -> Effect {
        let now = std::time::Instant::now();
        self.failed_images.retain(|_, retry_at| *retry_at > now);
        let tasks: Vec<_> = urls
            .into_iter()
            .filter(|url| !self.failed_images.contains_key(url))
            .filter(|url| self.requested_images.insert(url.clone()))
            .map(|url| {
                Effect::perform(download::bytes(url.clone()), move |bytes| {
                    Message::ImageFetched(url.clone(), bytes)
                })
            })
            .collect();
        Effect::batch(tasks)
    }

    /// Keeps a downloaded image. Returns `true` if it is the cover of the song that is playing.
    pub fn image_fetched(&mut self, url: String, bytes: Result<Vec<u8>, String>) -> bool {
        let Ok(bytes) = bytes else {
            self.requested_images.remove(&url);
            self.failed_images
                .insert(url, std::time::Instant::now() + IMAGE_RETRY_AFTER);
            return false;
        };
        let playing = self
            .playing_track()
            .is_some_and(|track| track.cover_url.as_deref() == Some(url.as_str()))
            || self.large_cover.as_deref() == Some(url.as_str());
        // Once in the disk cache the image is drawn from its file: only what is on screen is
        // in memory (iced's own cache of decoded images), not every image seen since starting.
        let path = download::image_cache_path(&url);
        let picture = if path.is_file() {
            crate::picture::Picture::file(path)
        } else {
            crate::picture::Picture::encoded(bytes)
        };
        self.images.insert(url, picture);
        playing
    }

    /// Whether image `url` was downloaded (and so is in the disk cache).
    pub fn has_image(&self, url: &str) -> bool {
        self.images.contains_key(url)
    }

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
    fn leave_collection(&mut self) {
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

    /// An image, ready to draw.
    pub fn image(&self, url: &str) -> Option<crate::picture::Picture> {
        self.images.get(url).cloned()
    }

    /// The cover to show for the song playing (`url` is its usual one): the large one once it
    /// is downloaded, else the usual one.
    pub fn playing_cover(&self, url: &str) -> Option<crate::picture::Picture> {
        self.large_cover
            .as_deref()
            .filter(|large| youtube::large_cover(url).as_deref() == Some(*large))
            .and_then(|large| self.image(large))
            .or_else(|| self.image(url))
    }

    /// Downloads the large cover for a song that started with cover `url`, dropping the one of
    /// the song before.
    pub fn fetch_large_cover(&mut self, url: &str) -> Effect {
        let large = youtube::large_cover(url);
        if large == self.large_cover {
            return Effect::none();
        }
        if let Some(old) = self.large_cover.take() {
            self.images.remove(&old);
            self.requested_images.remove(&old);
        }
        self.large_cover = large.clone();
        self.fetch_images(large.into_iter().collect())
    }

    /// Whether `url` is the large cover of the song playing.
    pub fn is_large_cover(&self, url: &str) -> bool {
        self.large_cover.as_deref() == Some(url)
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

    fn open_playlist(&mut self, id: &str) -> Option<&mut Collection> {
        let bare = crate::playlists::edit::bare_id;
        self.collection
            .as_mut()
            .filter(|collection| bare(&collection.id) == bare(id))
    }

    fn shared(&self) -> Shared<'_> {
        Shared {
            images: &self.images,
            covers: &self.covers,
            loading: self.loading.as_deref(),
            playing: self.playing_track().map(|track| track.id.as_str()),
        }
    }

    /// What the results screen draws.
    pub fn results(&self) -> Results<'_> {
        Results {
            query: &self.searched,
            status: &self.status,
            page: &self.page,
            filter: self.filter,
            error: self.error.as_deref(),
            shared: self.shared(),
        }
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
