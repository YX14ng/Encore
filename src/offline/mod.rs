//! Offline downloads: whole albums, playlists and artists' top songs kept on disk, playable
//! without a connection. The songs are plain audio files in the downloads folder
//! (`~/.local/share/encore/offline/` unless the user chose another), next to a small
//! `index.json` that lists the downloaded collections and `pending.json` with the ones still
//! downloading. No database.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use crate::effect::Effect;
use rust_i18n::t;

use crate::Message;
use crate::download;
use crate::youtube::Collection;

mod asking;
mod changes;
mod event;
mod folder;

pub use changes::Changes;
pub use event::Event;
pub use folder::move_downloads;

/// The downloads folder setting: whether the downloads are being moved, and the last error.
#[derive(Debug, Default)]
pub struct FolderStatus {
    pub moving: bool,
    pub error: Option<String>,
}

/// Where a collection stands, for its Download button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    NotDownloaded,
    /// Its whole song list is being fetched before the download starts.
    Preparing,
    /// Queued behind another download.
    Waiting,
    Downloading {
        done: usize,
        total: usize,
    },
    Downloaded,
    /// Downloaded, but this many songs could not be: downloading it again tries them.
    Incomplete {
        missing: usize,
    },
    /// Downloaded, but the playlist changed on YouTube Music since.
    Outdated(Changes),
}

/// The download in progress: one song at a time, so YouTube is not hammered.
struct Job {
    /// The collection, which is in `collections` from the moment it is queued.
    id: String,
    /// The position of the song downloading, which is also how many are done.
    next: usize,
    failed: usize,
    /// The id of the song downloading.
    in_flight: Option<String>,
    /// The song downloading was taken out of the collection: the songs after it moved up, so
    /// `next` already is the one to download after it.
    in_flight_removed: bool,
}

impl Job {
    fn new(id: String) -> Self {
        Self {
            id,
            next: 0,
            failed: 0,
            in_flight: None,
            in_flight_removed: false,
        }
    }
}

/// The downloaded collections and the downloads in progress.
///
/// A collection joins the list (and `index.json`) as soon as its download is asked for, and
/// `pending.json` lists the ones not finished yet. Encore picks those up when it starts again;
/// songs already on disk are skipped at once.
pub struct Offline {
    collections: Vec<Collection>,
    job: Option<Job>,
    /// Collections queued after the job, in order.
    waiting: Vec<String>,
    /// Collections whose whole song list is being fetched.
    preparing: HashSet<String>,
    error: Option<String>,
    /// A collection whose download was just asked for, until the app saves its covers.
    new: Option<Collection>,
    /// The song lists on YouTube Music of downloaded playlists that changed since.
    outdated: HashMap<String, Vec<crate::youtube::SearchTrack>>,
    /// How many songs of each finished download have no file (they failed to download).
    missing: HashMap<String, usize>,
    /// Every cover the downloaded collections use, so each image that arrives is looked up at
    /// once instead of through every song.
    image_index: HashSet<String>,
    /// The finished download whose button asks whether to remove it.
    asking: Option<String>,
    /// The YouTube Music client, whose session downloads the songs only Premium members get.
    session: Option<rustypipe::client::RustyPipe>,
}

impl Offline {
    /// Reads the index of downloaded collections and the unfinished downloads. A missing or
    /// broken file means none.
    pub fn load() -> Self {
        let collections: Vec<Collection> = read_json(&index_path()).unwrap_or_default();
        let mut pending: Vec<String> = read_json(&pending_path()).unwrap_or_default();
        pending.retain(|id| collections.iter().any(|collection| &collection.id == id));
        let missing = collections
            .iter()
            .filter(|collection| !pending.contains(&collection.id))
            .filter_map(|collection| {
                let missing = songs_missing(collection);
                (missing > 0).then(|| (collection.id.clone(), missing))
            })
            .collect();
        let mut pending = pending.into_iter();
        let mut offline = Self {
            job: pending.next().map(Job::new),
            waiting: pending.collect(),
            collections,
            preparing: HashSet::new(),
            error: None,
            new: None,
            outdated: HashMap::new(),
            missing,
            image_index: HashSet::new(),
            asking: None,
            session: None,
        };
        offline.index_images();
        offline
    }

    /// Lists again the covers the downloaded collections use, after they changed.
    fn index_images(&mut self) {
        self.image_index = self
            .collections
            .iter()
            .flat_map(image_urls)
            .map(str::to_string)
            .collect();
    }

    /// Goes on with the downloads that were not finished when Encore closed.
    pub fn resume(&mut self) -> Effect {
        self.download_next()
    }

    /// The downloaded collections, newest first, with the ones still downloading.
    pub fn collections(&self) -> &[Collection] {
        &self.collections
    }

    /// A downloaded (or downloading) collection by id.
    pub fn get(&self, id: &str) -> Option<&Collection> {
        self.collections
            .iter()
            .find(|collection| collection.id == id)
    }

    /// The last download error, if any.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Whether anything is downloading, waiting or being prepared.
    pub fn is_busy(&self) -> bool {
        self.job.is_some() || !self.waiting.is_empty() || !self.preparing.is_empty()
    }

    /// Where the collection `id` stands.
    pub fn state(&self, id: &str) -> State {
        if self.preparing.contains(id) {
            return State::Preparing;
        }
        if let Some(job) = self.job.as_ref().filter(|job| job.id == id) {
            let total = self.get(id).map_or(0, |collection| collection.tracks.len());
            return State::Downloading {
                done: job.next.min(total),
                total,
            };
        }
        if self.waiting.iter().any(|waiting| waiting == id) {
            return State::Waiting;
        }
        if let Some(changes) = self.changes_of(id) {
            State::Outdated(changes)
        } else if let Some(&missing) = self.missing.get(id) {
            State::Incomplete { missing }
        } else if self.get(id).is_some() {
            State::Downloaded
        } else {
            State::NotDownloaded
        }
    }

    /// Whether Download can start on `id`: it was never downloaded, or some of its songs failed
    /// and can be tried again (the ones already on disk are kept).
    pub fn can_download(&self, id: &str) -> bool {
        matches!(
            self.state(id),
            State::NotDownloaded | State::Incomplete { .. }
        )
    }

    /// Notes that the whole song list of `id` is being fetched for a download.
    pub fn prepare(&mut self, id: &str) {
        self.preparing.insert(id.to_string());
    }

    /// Queues every song of `collection`, and starts if nothing else is downloading.
    pub fn start(&mut self, collection: Collection) -> Effect {
        self.preparing.remove(&collection.id);
        let id = collection.id.clone();
        if self.job.as_ref().is_some_and(|job| job.id == id) || self.waiting.contains(&id) {
            return Effect::none();
        }
        self.error = None;
        self.outdated.remove(&id);
        self.missing.remove(&id);
        self.collections.retain(|kept| kept.id != id);
        self.new = Some(collection.clone());
        self.collections.insert(0, collection);
        if self.job.is_none() {
            self.job = Some(Job::new(id));
        } else {
            self.waiting.push(id);
        }
        self.save_all();
        self.download_next()
    }

    /// Moves on after song `song` of collection `collection` finished (or failed) downloading.
    pub fn track_done(
        &mut self,
        collection: &str,
        song: &str,
        result: Result<PathBuf, String>,
    ) -> Effect {
        let Some(job) = self
            .job
            .as_mut()
            .filter(|job| job.id == collection && job.in_flight.as_deref() == Some(song))
        else {
            // Its download was removed meanwhile: the file goes too, unless a download uses it.
            self.forget_late_file(song, &result);
            return Effect::none();
        };
        job.in_flight = None;
        if std::mem::take(&mut job.in_flight_removed) {
            // Its file came after the song left the collection.
            self.forget_late_file(song, &result);
            return self.download_next();
        }
        if let Err(error) = &result {
            job.failed += 1;
            crate::playback_log::note(format!("offline download of {song} failed: {error}"));
        }
        job.next += 1;
        self.download_next()
    }

    /// Deletes the file of `song` that came after the song left its download, unless another
    /// download uses it.
    fn forget_late_file(&self, song: &str, result: &Result<PathBuf, String>) {
        // Tests must never touch the user's downloads.
        if let Ok(path) = result
            && !self.is_used(song)
            && !cfg!(test)
        {
            let _ = std::fs::remove_file(path);
        }
    }

    /// Whether a downloaded collection has song `song`.
    fn is_used(&self, song: &str) -> bool {
        self.collections
            .iter()
            .any(|collection| collection.tracks.iter().any(|track| track.id == song))
    }

    /// Lets the downloads use `client`'s session for the songs only Premium members get.
    pub fn set_session(&mut self, client: Option<rustypipe::client::RustyPipe>) {
        self.session = client;
    }

    /// Starts the next song of the download in progress, unless one is downloading already:
    /// songs download one at a time.
    fn download_next(&mut self) -> Effect {
        loop {
            let Some(job) = &self.job else {
                return Effect::none();
            };
            if job.in_flight.is_some() {
                return Effect::none();
            }
            let collection = job.id.clone();
            let song = self
                .get(&job.id)
                .and_then(|collection| collection.tracks.get(job.next))
                .map(|track| track.id.clone());
            if let Some(song) = song {
                if let Some(job) = &mut self.job {
                    job.in_flight = Some(song.clone());
                }
                let session = self.session.clone();
                return Effect::perform(
                    download::keep_offline(song.clone(), session),
                    move |result| Message::Downloads(Event::TrackDone(collection, song, result)),
                );
            }
            // Every song was tried: the next collection in line, if any.
            self.finish_job();
        }
    }

    fn finish_job(&mut self) {
        let Some(job) = self.job.take() else {
            return;
        };
        if job.failed > 0 {
            let total = self
                .get(&job.id)
                .map_or(0, |collection| collection.tracks.len());
            self.error =
                Some(t!("offline.some_failed", failed = job.failed, total = total).into_owned());
            self.missing.insert(job.id.clone(), job.failed);
        }
        if !self.waiting.is_empty() {
            self.job = Some(Job::new(self.waiting.remove(0)));
        }
        self.save_all();
    }

    /// The unfinished downloads, the one in progress first.
    fn pending(&self) -> Vec<String> {
        self.job
            .iter()
            .map(|job| job.id.clone())
            .chain(self.waiting.iter().cloned())
            .collect()
    }

    fn save_all(&mut self) {
        self.index_images();
        // Tests must never touch the user's downloads.
        if cfg!(test) {
            return;
        }
        let saved = save(&self.collections).and_then(|()| save_pending(&self.pending()));
        if let Err(error) = saved {
            self.error = Some(t!("offline.save_failed", error = error).into_owned());
        }
    }

    /// Takes song `song` out of the downloaded collection `id`, deleting its file unless
    /// another download uses it.
    pub fn remove_song(&mut self, id: &str, song: &str) {
        let Some(collection) = self
            .collections
            .iter_mut()
            .find(|collection| collection.id == id)
        else {
            return;
        };
        let Some(position) = collection.tracks.iter().position(|track| track.id == song) else {
            return;
        };
        collection.tracks.remove(position);
        // A download in progress goes on from the same song, or from the one after the song
        // that was downloading.
        if let Some(job) = self.job.as_mut().filter(|job| job.id == id) {
            if position < job.next {
                job.next -= 1;
            } else if position == job.next && job.in_flight.is_some() {
                job.in_flight_removed = true;
            }
        }
        let still_used = self.is_used(song);
        // Tests must never touch the user's downloads.
        if !still_used
            && !cfg!(test)
            && let Some(path) = download::find_cached(&download::offline_dir(), song)
        {
            // A file that is already gone is fine.
            let _ = std::fs::remove_file(path);
        }
        self.save_all();
    }

    /// Deletes a downloaded collection and the songs no other download uses. The next
    /// download in line starts if this one was downloading.
    pub fn remove(&mut self, id: &str) -> Effect {
        let Some(position) = self
            .collections
            .iter()
            .position(|collection| collection.id == id)
        else {
            return Effect::none();
        };
        let removed = self.collections.remove(position);
        self.waiting.retain(|waiting| waiting != id);
        if self.job.as_ref().is_some_and(|job| job.id == id) {
            self.job = None;
            if !self.waiting.is_empty() {
                self.job = Some(Job::new(self.waiting.remove(0)));
            }
        }
        self.outdated.remove(id);
        self.missing.remove(id);
        self.forget_files(&removed);
        self.save_all();
        self.download_next()
    }
}

impl Offline {
    /// The collection whose download was just asked for, once, so its covers get saved.
    pub fn take_new(&mut self) -> Option<Collection> {
        self.new.take()
    }

    /// Every saved cover of the downloaded collections, to show them without a connection.
    pub fn saved_images(&self) -> Vec<(String, PathBuf)> {
        let urls: HashSet<&str> = self.collections.iter().flat_map(image_urls).collect();
        let dir = images_dir();
        urls.into_iter()
            .map(|url| (url.to_string(), dir.join(image_file_name(url))))
            .filter(|(_, path)| path.is_file())
            .collect()
    }

    /// Whether `url` is a cover of a downloaded collection that is not saved yet.
    pub fn wants_image(&self, url: &str) -> bool {
        self.image_index.contains(url) && !images_dir().join(image_file_name(url)).exists()
    }
}

/// Keeps cover `url` for the downloads, away from the window's thread.
pub fn save_image(url: String, bytes: Vec<u8>) -> Effect {
    Effect::discard(tokio::task::spawn_blocking(move || {
        if std::fs::create_dir_all(images_dir()).is_ok() {
            // A cover that fails to save only means a gray square offline.
            let _ = crate::store::write_atomic(&images_dir().join(image_file_name(&url)), &bytes);
        }
    }))
}

/// Keeps covers `urls`, already in the image cache, for the downloads, away from the window's
/// thread.
pub fn save_cached_images(urls: Vec<String>) -> Effect {
    Effect::discard(tokio::task::spawn_blocking(move || {
        if std::fs::create_dir_all(images_dir()).is_err() {
            return;
        }
        for url in urls {
            if let Some(bytes) = download::cached_image(&url) {
                // A cover that fails to save only means a gray square offline.
                let _ =
                    crate::store::write_atomic(&images_dir().join(image_file_name(&url)), &bytes);
            }
        }
    }))
}

impl Offline {}

/// The covers a collection shows: its own image and each song's cover.
pub fn image_urls(collection: &Collection) -> impl Iterator<Item = &str> {
    collection.image_url.as_deref().into_iter().chain(
        collection
            .tracks
            .iter()
            .filter_map(|track| track.cover_url.as_deref()),
    )
}

fn images_dir() -> PathBuf {
    download::offline_dir().join("images")
}

/// A file name for an image URL that is the same on every run (64-bit FNV-1a in hex).
pub fn image_file_name(url: &str) -> String {
    let hash = url.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    format!("{hash:016x}")
}

/// The downloaded collections, in `dir` (the downloads folder).
const INDEX: &str = "index.json";
/// The collections not fully downloaded yet.
const PENDING: &str = "pending.json";

fn index_path() -> PathBuf {
    download::offline_dir().join(INDEX)
}

fn pending_path() -> PathBuf {
    download::offline_dir().join(PENDING)
}

fn read_json<T: serde::de::DeserializeOwned>(path: &std::path::Path) -> Option<T> {
    crate::store::load(path)
}

fn write_json<T: serde::Serialize>(path: &std::path::Path, value: &T) -> Result<(), String> {
    crate::store::save(path, value)
}

fn save(collections: &[Collection]) -> Result<(), String> {
    write_json(&index_path(), &collections)
}

fn save_pending(pending: &[String]) -> Result<(), String> {
    if pending.is_empty() {
        // A file that is already gone is fine.
        let _ = std::fs::remove_file(pending_path());
        return Ok(());
    }
    write_json(&pending_path(), &pending)
}

/// The songs of `removed` that no remaining download needs.
/// How many songs of `collection` have no file in the downloads folder.
fn songs_missing(collection: &Collection) -> usize {
    let dir = download::offline_dir();
    collection
        .tracks
        .iter()
        .filter(|track| download::find_cached(&dir, &track.id).is_none())
        .count()
}

pub fn songs_to_delete(removed: &Collection, remaining: &[Collection]) -> Vec<String> {
    let kept: HashSet<&str> = remaining
        .iter()
        .flat_map(|collection| &collection.tracks)
        .map(|track| track.id.as_str())
        .collect();
    removed
        .tracks
        .iter()
        .filter(|track| !kept.contains(track.id.as_str()))
        .map(|track| track.id.clone())
        .collect()
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::youtube::{SearchTrack, TileKind};

    pub(super) fn collection(id: &str, songs: &[&str]) -> Collection {
        Collection {
            id: id.to_string(),
            kind: TileKind::Playlist,
            title: id.to_string(),
            subtitle: String::new(),
            image_url: None,
            tracks: songs
                .iter()
                .map(|song| SearchTrack {
                    artists: Vec::new(),
                    id: (*song).to_string(),
                    title: (*song).to_string(),
                    artist: String::new(),
                    album: String::new(),
                    duration: 0,
                    cover_url: None,
                    entry: None,
                })
                .collect(),
            artist: None,
        }
    }

    #[test]
    fn image_names_are_stable_and_distinct() {
        assert_eq!(image_file_name(""), "cbf29ce484222325");
        assert_eq!(image_file_name("a"), "af63dc4c8601ec8c");
        assert_ne!(
            image_file_name("https://x/1"),
            image_file_name("https://x/2")
        );
    }

    #[test]
    fn keeps_songs_that_other_downloads_use() {
        let removed = collection("a", &["x", "y", "z"]);
        let others = [collection("b", &["y"])];
        assert_eq!(songs_to_delete(&removed, &others), vec!["x", "z"]);
    }

    #[test]
    fn the_index_round_trips_through_json() {
        let list = vec![collection("a", &["x"]), collection("b", &["y", "z"])];
        let json = serde_json::to_string(&list).expect("serialize");
        let back: Vec<Collection> = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, list);
    }

    pub(super) fn offline_with(collections: Vec<Collection>) -> Offline {
        let mut offline = Offline {
            collections,
            job: None,
            waiting: Vec::new(),
            preparing: HashSet::new(),
            error: None,
            new: None,
            outdated: HashMap::new(),
            missing: HashMap::new(),
            image_index: HashSet::new(),
            asking: None,
            session: None,
        };
        offline.index_images();
        offline
    }

    #[test]
    fn only_covers_of_downloads_are_wanted() {
        let mut kept = collection("a", &["x"]);
        kept.image_url = Some("https://lh3.googleusercontent.com/a".to_string());
        let mut offline = offline_with(vec![kept]);
        assert!(offline.wants_image("https://lh3.googleusercontent.com/a"));
        assert!(!offline.wants_image("https://lh3.googleusercontent.com/other"));
        let _ = offline.remove("a");
        assert!(!offline.wants_image("https://lh3.googleusercontent.com/a"));
    }

    #[test]
    fn reports_the_state_of_a_collection() {
        let mut offline = offline_with(vec![
            collection("done", &["x"]),
            collection("busy", &["a", "b", "c"]),
            collection("later", &["d"]),
        ]);
        offline.job = Some(Job {
            id: "busy".to_string(),
            next: 1,
            failed: 0,
            in_flight: None,
            in_flight_removed: false,
        });
        offline.waiting.push("later".to_string());
        offline.prepare("asked");
        assert_eq!(offline.state("done"), State::Downloaded);
        assert_eq!(offline.state("other"), State::NotDownloaded);
        assert_eq!(
            offline.state("busy"),
            State::Downloading { done: 1, total: 3 }
        );
        assert_eq!(offline.state("later"), State::Waiting);
        assert_eq!(offline.state("asked"), State::Preparing);
        assert!(offline.is_busy());
    }

    #[test]
    fn the_unfinished_downloads_come_first_in_line() {
        let mut offline = offline_with(vec![collection("a", &[]), collection("b", &[])]);
        offline.job = Some(Job::new("a".to_string()));
        offline.waiting.push("b".to_string());
        assert_eq!(offline.pending(), vec!["a", "b"]);
        // "a" has no songs left: "b" takes its place.
        offline.finish_job();
        assert_eq!(offline.pending(), vec!["b"]);
        offline.finish_job();
        assert!(offline.pending().is_empty());
        assert!(!offline.is_busy());
    }

    #[test]
    fn a_song_leaves_a_download_and_the_download_goes_on_from_the_same_song() {
        let mut offline = offline_with(vec![collection("a", &["x", "y", "z"])]);
        offline.job = Some(Job {
            id: "a".to_string(),
            next: 2,
            failed: 0,
            in_flight: Some("z".to_string()),
            in_flight_removed: false,
        });
        offline.remove_song("a", "x");
        let ids: Vec<&str> = offline
            .get("a")
            .expect("a")
            .tracks
            .iter()
            .map(|t| t.id.as_str())
            .collect();
        assert_eq!(ids, ["y", "z"]);
        assert_eq!(offline.state("a"), State::Downloading { done: 1, total: 2 });
    }

    #[test]
    fn taking_out_the_song_downloading_does_not_skip_the_one_after_it() {
        let mut offline = offline_with(vec![collection("a", &["x", "y", "z"])]);
        offline.job = Some(Job::new("a".to_string()));
        let _ = offline.download_next();
        let _ = offline.track_done("a", "x", Ok(PathBuf::from("x.webm")));
        assert_eq!(offline.state("a"), State::Downloading { done: 1, total: 3 });
        // y is downloading when it is taken out.
        offline.remove_song("a", "y");
        let _ = offline.track_done("a", "y", Ok(PathBuf::from("y.webm")));
        let job = offline.job.as_ref().expect("still downloading");
        assert_eq!(
            job.in_flight.as_deref(),
            Some("z"),
            "z is next, not skipped"
        );
        assert_eq!(offline.state("a"), State::Downloading { done: 1, total: 2 });
        let _ = offline.track_done("a", "z", Ok(PathBuf::from("z.webm")));
        assert_eq!(offline.state("a"), State::Downloaded);
    }

    #[test]
    fn a_second_download_waits_for_the_song_downloading() {
        let mut offline = offline_with(vec![collection("a", &["x", "y"])]);
        offline.job = Some(Job::new("a".to_string()));
        let _ = offline.download_next();
        let queued = offline.start(collection("b", &["z"]));
        assert_eq!(
            queued.units(),
            0,
            "x is still downloading: nothing else starts"
        );
        assert_eq!(offline.state("b"), State::Waiting);
        let next = offline.track_done("a", "x", Ok(PathBuf::from("x.webm")));
        assert_eq!(next.units(), 1, "then y");
        assert_eq!(offline.state("a"), State::Downloading { done: 1, total: 2 });
    }

    #[test]
    fn removing_the_download_in_progress_starts_the_next_from_its_first_song() {
        let mut offline = offline_with(vec![collection("a", &["x", "y"])]);
        offline.job = Some(Job::new("a".to_string()));
        let _ = offline.download_next();
        let _ = offline.start(collection("b", &["z", "w"]));
        let next = offline.remove("a");
        assert_eq!(next.units(), 1, "b starts at once");
        // x comes after its download was removed: it is not taken for b's first song.
        let late = offline.track_done("a", "x", Ok(PathBuf::from("x.webm")));
        assert_eq!(late.units(), 0);
        assert_eq!(offline.state("b"), State::Downloading { done: 0, total: 2 });
        let job = offline.job.as_ref().expect("b downloading");
        assert_eq!(job.in_flight.as_deref(), Some("z"));
    }

    #[test]
    fn songs_that_failed_can_be_downloaded_again() {
        let mut offline = offline_with(vec![collection("a", &["x", "y"])]);
        offline.job = Some(Job::new("a".to_string()));
        let _ = offline.download_next();
        let _ = offline.track_done("a", "x", Err("gone".to_string()));
        let _ = offline.track_done("a", "y", Ok(PathBuf::from("y.webm")));
        assert_eq!(offline.state("a"), State::Incomplete { missing: 1 });
        let again = offline.get("a").cloned().expect("a");
        let _ = offline.start(again);
        assert_eq!(offline.state("a"), State::Downloading { done: 0, total: 2 });
    }

    #[test]
    fn a_download_is_asked_for_when_nothing_or_not_everything_is_downloaded() {
        let mut offline = offline_with(vec![collection("a", &["x"]), collection("b", &["y"])]);
        offline.missing.insert("a".to_string(), 1);
        assert!(offline.can_download("a"), "songs are missing");
        assert!(!offline.can_download("b"), "already downloaded");
        assert!(offline.can_download("c"), "never downloaded");
        offline.prepare("c");
        assert!(!offline.can_download("c"), "already being prepared");
    }
}
