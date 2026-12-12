//! Everything that talks to YouTube Music: suggestions and searching (`searching`), opening
//! albums, artists and playlists (`collections`) and downloading images (`images`). The audio
//! player and its queue are in `playback`.

mod ahead;
mod collections;
mod images;
mod passing;
mod playback;
mod recent;
mod searching;
mod suggestions;

pub use playback::Ready;

use std::collections::{HashMap, HashSet};

use rustypipe::client::RustyPipe;

use crate::audio_settings::AudioSettings;
use crate::download;
use crate::mixer::Mixer;
use crate::queue::{Queue, Repeat};
use crate::search::{Filter, Shared, Status};
use crate::silence::SongFile;
use crate::youtube::{self, Collection, SearchPage, Tile};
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

    pub(super) fn shared(&self) -> Shared<'_> {
        Shared {
            images: &self.images,
            covers: &self.covers,
            loading: self.loading.as_deref(),
            playing: self.playing_track().map(|track| track.id.as_str()),
        }
    }
}
