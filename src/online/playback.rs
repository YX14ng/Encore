//! Playing songs: the queue, downloading the next song so it follows with no gap (or fades in),
//! autoplay's similar songs, and mpv through the mixer.

use iced::Task;
use rust_i18n::t;

use super::{Online, Poll};

/// How many songs after the next one are downloaded ahead.
const WARM_AHEAD: usize = 2;
use crate::Message;
use crate::audio_settings::AudioSettings;
use crate::download;
use crate::mixer::Mixer;
use crate::playback_log;
use crate::queue::{Queue, Repeat};
use crate::silence::{self, SongFile};
use crate::youtube::{self, SearchTrack, TopResult};

/// What became of a song's download.
pub enum Ready {
    /// It plays; the task downloads the song after it.
    Started(SearchTrack, Task<Message>),
    /// It cannot be played (gone from YouTube, no connection).
    Failed {
        index: usize,
        title: String,
        error: String,
    },
    /// Another song was picked meanwhile.
    Ignored,
}

/// How long a song may take to download before Play starts its download again.
const STALLED: std::time::Duration = std::time::Duration::from_secs(20);

/// How long mpv may stay idle after being handed a file before the file counts as one it
/// cannot open. Opening a local file takes milliseconds; the margin is for a busy disk.
const NOT_OPENED_AFTER: std::time::Duration = std::time::Duration::from_secs(8);

/// Whether mpv gave up on the file it was handed `opening_since`: it is idle and never said
/// where it was in the file.
fn not_opened(
    opening_since: Option<std::time::Instant>,
    idle: bool,
    now: std::time::Instant,
) -> bool {
    idle && opening_since
        .is_some_and(|since| now.saturating_duration_since(since) >= NOT_OPENED_AFTER)
}

impl Online {
    /// The top result's Play button: plays the song, or opens and plays the collection.
    /// Returns `true` if a collection is being opened, so the app can show it.
    pub fn play_top(&mut self) -> (bool, Task<Message>) {
        match self.page.top.clone() {
            Some(TopResult::Track(track)) => {
                let mut queue = vec![track.clone()];
                queue.extend(
                    self.page
                        .songs
                        .iter()
                        .filter(|song| song.id != track.id)
                        .cloned(),
                );
                (false, self.play_queue(queue, 0))
            }
            Some(TopResult::Tile(tile)) => (true, self.open_and_play(tile)),
            None => (false, Task::none()),
        }
    }

    /// Replaces the queue with `tracks` and plays song `index`; with shuffle on, the rest play
    /// in random order.
    pub fn play_queue(&mut self, tracks: Vec<SearchTrack>, index: usize) -> Task<Message> {
        // The open collection's songs: the pages of it that load later join the queue.
        let source = self
            .collection
            .as_ref()
            .filter(|collection| collection.tracks == tracks)
            .map(|collection| collection.id.clone());
        self.queue
            .replace(tracks, index, self.shuffle, &mut self.rng);
        if let Some(id) = source {
            self.queue.set_source(&id);
        }
        self.play(index)
    }

    /// Plays all of `tracks` (an album's or playlist's Play button): from the first song, or
    /// with shuffle on (`shuffle` turns it on) from a random one, so no song always starts.
    pub fn play_all(&mut self, tracks: Vec<SearchTrack>, shuffle: bool) -> Task<Message> {
        self.shuffle |= shuffle;
        let first = crate::queue::first_song(tracks.len(), self.shuffle, &mut self.rng);
        self.play_queue(tracks, first)
    }

    /// Adds `track` at the end of the queue, or plays it when nothing is queued.
    pub fn add_to_queue(&mut self, track: SearchTrack) -> Task<Message> {
        if !self.is_active() {
            return self.play_queue(vec![track], 0);
        }
        self.queue.add(track);
        self.prefetch_next()
    }

    /// Puts `track` right after the song playing, or plays it when nothing is queued.
    pub fn play_next(&mut self, track: SearchTrack) -> Task<Message> {
        if !self.is_active() {
            return self.play_queue(vec![track], 0);
        }
        let index = self.queue.add(track);
        self.queue.play_next(index);
        self.prefetch_next()
    }

    /// Plays `track` followed by the similar songs YouTube found for it, in their order.
    pub fn play_radio(&mut self, track: SearchTrack, songs: Vec<SearchTrack>) -> Task<Message> {
        let mut queue = vec![track];
        for song in songs {
            if queue.iter().all(|queued| queued.id != song.id) {
                queue.push(song);
            }
        }
        // A radio plays in its own order, whatever shuffle says.
        self.queue.replace(queue, 0, false, &mut self.rng);
        self.play(0)
    }

    /// Moves song `index` of the queue to play right after the current one.
    pub fn queue_play_next(&mut self, index: usize) -> Task<Message> {
        self.queue.play_next(index);
        self.prefetch_next()
    }

    /// Takes song `index` out of the queue.
    pub fn queue_remove(&mut self, index: usize) -> Task<Message> {
        self.queue.remove(index);
        // Taking out the last song lets autoplay ask again for similar songs.
        self.radio_for = None;
        self.prefetch_next()
    }

    /// Takes every song after the current one out of the queue.
    pub fn queue_clear(&mut self) -> Task<Message> {
        self.queue.clear_upcoming();
        self.next_file = None;
        // With autoplay on, similar songs take the cleared ones' place.
        self.radio_for = None;
        self.prefetch_next()
    }

    /// The queue, for the queue panel.
    /// Downloads the covers of the song loading or playing and of the songs up next that the
    /// queue panel shows first; covers asked for before are not asked again.
    pub fn fetch_queue_covers(&mut self) -> Task<Message> {
        const AHEAD: usize = 20;
        let current = self.loading_track().or_else(|| self.queue.playing_track());
        let upcoming = self
            .queue
            .upcoming()
            .iter()
            .take(AHEAD)
            .filter_map(|&index| self.queue.get(index));
        let urls: Vec<String> = current
            .into_iter()
            .chain(upcoming)
            .filter_map(|track| track.cover_url.as_ref())
            .filter(|url| !self.requested_images.contains(*url))
            .cloned()
            .collect();
        if urls.is_empty() {
            Task::none()
        } else {
            self.fetch_images(urls)
        }
    }

    pub fn queue(&self) -> &Queue {
        &self.queue
    }

    /// Turns shuffle on or off for the queue and the queues to come, and downloads the song
    /// that now plays next.
    pub fn set_shuffle(&mut self, shuffle: bool) -> Task<Message> {
        self.shuffle = shuffle;
        self.queue.set_shuffle(shuffle, &mut self.rng);
        self.prefetch_next()
    }

    /// Changes the repeat mode, and with it the song that comes next.
    pub fn set_repeat(&mut self, repeat: Repeat) -> Task<Message> {
        self.repeat = repeat;
        self.prefetch_next()
    }

    /// Turns autoplay on or off. On, it fills the queue if it is running out.
    pub fn set_autoplay(&mut self, autoplay: bool) -> Task<Message> {
        self.autoplay = autoplay;
        self.prefetch_next()
    }

    /// Whether autoplay is on, for the queue panel.
    pub fn autoplay(&self) -> bool {
        self.autoplay
    }

    /// Asks for songs like the one playing when nothing comes after it, once per song.
    fn fill_from_radio(&mut self) -> Task<Message> {
        let Some(seed) = self.queue.playing_track().map(|track| track.id.clone()) else {
            return Task::none();
        };
        if !self.autoplay || self.radio_for.as_deref() == Some(seed.as_str()) {
            return Task::none();
        }
        let Some(client) = self.client.clone() else {
            return Task::none();
        };
        self.radio_for = Some(seed.clone());
        Task::perform(youtube::radio(client, seed.clone()), move |songs| {
            Message::RadioLoaded(seed.clone(), songs)
        })
    }

    /// Adds autoplay's similar songs, if the queue still runs out, and downloads the next one.
    /// A failed request only means the queue ends; it is asked again on the next song.
    pub fn radio_loaded(
        &mut self,
        seed: String,
        songs: Result<Vec<SearchTrack>, String>,
    ) -> Task<Message> {
        let Ok(songs) = songs else {
            if self.radio_for.as_deref() == Some(seed.as_str()) {
                self.radio_for = None;
            }
            return Task::none();
        };
        // Songs like one that is not playing anymore belong to another queue.
        let playing = self.queue.playing_track().map(|track| track.id.as_str());
        let late = self.radio_for.as_deref() != Some(seed.as_str()) || playing != Some(&seed);
        if late || !self.autoplay || !self.is_active() || self.following().is_some() {
            return Task::none();
        }
        self.queue.add_suggested(songs);
        // The song may have ended while the radio loaded; then the first similar one plays.
        let ended = self.loading.is_none() && self.mixer.as_ref().is_some_and(Mixer::is_idle);
        match self.following() {
            Some(next) if ended => self.play(next),
            _ => self.prefetch_next(),
        }
    }

    /// The song that comes after the current one: itself with repeat one, and the first one
    /// after the last with repeat all.
    fn following(&self) -> Option<usize> {
        match self.repeat {
            Repeat::One => self.queue.playing(),
            Repeat::All => self.queue.next(true),
            Repeat::Off => self.queue.next(false),
        }
    }

    /// Forgets the song queued in mpv and downloads the one that now comes next, so it can
    /// follow with no gap (or fade in).
    fn prefetch_next(&mut self) -> Task<Message> {
        self.forget_queued();
        if self.following().is_none() {
            return self.fill_from_radio();
        }
        let next = self
            .following()
            .and_then(|next| self.queue.get(next))
            .map_or_else(Task::none, |next| {
                let id = next.id.clone();
                Task::perform(
                    silence::song_file(id.clone(), self.source(), self.skip_silence),
                    move |song| Message::Prefetched(id.clone(), song),
                )
            });
        Task::batch([next, self.warm_up()])
    }

    /// Downloads the songs after the next one into the cache, so skipping ahead does not wait
    /// for YouTube (which holds every new download back for several seconds).
    fn warm_up(&mut self) -> Task<Message> {
        if self.repeat == Repeat::One {
            return Task::none();
        }
        let source = self.source();
        let ids: Vec<String> = self
            .queue
            .upcoming()
            .iter()
            .skip(1)
            .take(WARM_AHEAD)
            .filter_map(|&index| self.queue.get(index))
            .map(|track| track.id.clone())
            .filter(|id| !download::is_cached(id, &source))
            .filter(|id| self.warming.insert(id.clone()))
            .collect();
        Task::batch(ids.into_iter().map(|id| {
            Task::perform(download::audio(id.clone(), source.clone()), move |_| {
                Message::WarmedUp(id.clone())
            })
        }))
    }

    /// A song downloaded ahead finished (or failed: it is tried again when it comes up).
    pub fn warmed_up(&mut self, id: &str) {
        self.warming.remove(id);
    }

    fn forget_queued(&mut self) {
        if self.queued.take().is_some()
            && let Some(mixer) = &self.mixer
        {
            mixer.clear_queued();
        }
    }

    /// Keeps a downloaded next song for crossfading, and queues it in mpv to follow the
    /// current one with no gap.
    pub fn prefetched(&mut self, id: String, song: Result<SongFile, String>) {
        let song = match song {
            Ok(song) => song,
            Err(error) => {
                playback_log::note(format!("prefetch of {id} failed: {error}"));
                return;
            }
        };
        // The order may have changed while it downloaded (shuffle, a song added next); then
        // it is not the next song anymore, and the one that is gets its own download.
        let Some(next) = self
            .following()
            .filter(|&next| self.queue.get(next).is_some_and(|track| track.id == id))
        else {
            return;
        };
        if let (Some(mixer), None) = (&self.mixer, &self.loading)
            && mixer.queue_next(&song).is_ok()
        {
            self.queued = Some(next);
        }
        self.next_file = Some((id, song));
    }

    /// The song mpv went on into by itself, once it does, with the download of the one after
    /// it.
    pub fn went_on(&mut self) -> Option<(SearchTrack, Task<Message>)> {
        let next = self.queued?;
        if !self.mixer.as_ref()?.went_on() {
            return None;
        }
        self.queued = None;
        self.playing_file = self.next_file.take().map(|(_, song)| song.path);
        self.queue.set_playing(next);
        playback_log::note(format!("went on into #{next}"));
        self.opening();
        let track = self.queue.get(next)?.clone();
        Some((track, self.prefetch_next()))
    }

    /// The file of the song that is playing.
    pub fn playing_file(&self) -> Option<&std::path::Path> {
        self.playing_file.as_deref()
    }

    /// Fades into the next song when the current one is `seconds` from its end (in real time,
    /// so at the playing `speed`) and the next song is downloaded. Returns the song that
    /// started and the download of the one after it.
    pub fn crossfade(
        &mut self,
        seconds: u32,
        speed: f32,
        wrap: bool,
    ) -> Option<(SearchTrack, Task<Message>)> {
        let mixer = self.mixer.as_mut()?;
        if seconds == 0 || mixer.is_fading() || self.loading.is_some() {
            return None;
        }
        let left = (mixer.end()? - mixer.position()?) / f64::from(speed.max(0.1));
        if left > f64::from(seconds) {
            return None;
        }
        let next = self.queue.next(wrap)?;
        let track = self.queue.get(next)?.clone();
        let (id, song) = self.next_file.as_ref()?;
        if *id != track.id {
            return None;
        }
        let length = std::time::Duration::from_secs_f64(left.max(1.0));
        if let Err(error) = mixer.crossfade_to(song, length) {
            self.error = Some(error);
            return None;
        }
        self.playing_file = Some(song.path.clone());
        self.next_file = None;
        self.queued = None;
        self.queue.set_playing(next);
        self.opening();
        Some((track, self.prefetch_next()))
    }

    /// Moves a running crossfade along.
    /// Whether two songs are crossfading, which needs its volumes set many times a second.
    pub fn is_fading(&self) -> bool {
        self.mixer.as_ref().is_some_and(Mixer::is_fading)
    }

    pub fn step_fade(&mut self) {
        if let Some(mixer) = &mut self.mixer {
            mixer.step();
        }
    }

    /// The sound outputs that can be picked, asked of mpv now.
    pub fn audio_devices(&self) -> Vec<crate::audio::Device> {
        self.mixer.as_ref().map(Mixer::devices).unwrap_or_default()
    }

    /// Where songs are downloaded from: the chosen quality, with the session when signed in.
    /// With Premium the session has no ads, and so no wait for one before the download.
    fn source(&self) -> download::Source {
        let cookie = self
            .client
            .as_ref()
            .and_then(|client| client.user_auth_cookie_header());
        download::Source {
            quality: self.quality,
            cookie,
        }
    }

    /// Applies the audio screen's settings to mpv. Skipping silence and the quality start with
    /// the next song that downloads.
    pub fn apply_audio(&mut self, settings: &AudioSettings) -> Result<(), String> {
        self.skip_silence = settings.skip_silence;
        self.quality = settings.quality;
        match &mut self.mixer {
            Some(mixer) => mixer.apply(settings),
            None => Ok(()),
        }
    }

    /// Downloads song `index` of the queue (or takes it from the cache) so it can play.
    pub fn play(&mut self, index: usize) -> Task<Message> {
        let Some(id) = self.queue.get(index).map(|track| track.id.clone()) else {
            return Task::none();
        };
        self.error = None;
        playback_log::note(format!("play {id} (#{index})"));
        self.loading = Some(id.clone());
        self.loading_started = Some((index, std::time::Instant::now()));
        self.held = false;
        // The song playing now must not go on into the queued one while this one downloads,
        // nor keep playing under the new song's name.
        self.forget_queued();
        if let Some(mixer) = &mut self.mixer {
            mixer.set_paused(true);
        }
        Task::perform(
            silence::song_file(id, self.source(), self.skip_silence),
            move |song| Message::AudioReady(index, song),
        )
    }

    /// Starts the downloaded file. Returns the song that started, and prefetches the next one.
    pub fn audio_ready(&mut self, index: usize, song: Result<SongFile, String>) -> Ready {
        let Some(track) = self.queue.get(index) else {
            playback_log::note(format!("ready #{index} ignored: not in the queue"));
            return Ready::Ignored;
        };
        if self.loading.as_deref() != Some(track.id.as_str()) {
            // Another song was picked while this one was downloading.
            playback_log::note(format!(
                "ready {} ignored: loading {:?}",
                track.id, self.loading
            ));
            return Ready::Ignored;
        }
        let id = track.id.clone();
        let title = track.title.clone();
        self.loading = None;
        self.loading_started = None;

        let started = song.and_then(|song| {
            let mixer = self
                .mixer
                .as_mut()
                .ok_or_else(|| t!("online.mpv_not_started").into_owned())?;
            mixer.play(&song)?;
            if self.held {
                mixer.set_paused(true);
            }
            Ok(song.path)
        });
        match started {
            Ok(path) => {
                playback_log::note(format!("started {id}"));
                self.playing_file = Some(path);
            }
            Err(error) => {
                playback_log::note(format!("failed {id}: {error}"));
                self.error = Some(error.clone());
                return Ready::Failed {
                    index,
                    title,
                    error,
                };
            }
        }

        self.queue.set_playing(index);
        self.opening();
        match self.queue.get(index).cloned() {
            Some(track) => Ready::Started(track, self.prefetch_next()),
            None => Ready::Ignored,
        }
    }

    /// Whether the song that is starting waits paused (pause was pressed while it downloaded).
    pub fn held(&self) -> bool {
        self.held
    }

    /// Makes the song downloading start paused, or not.
    pub fn hold(&mut self, held: bool) {
        self.held = held;
    }

    /// The current song was handed to mpv: until mpv reports a position, idle means opening.
    fn opening(&mut self) {
        self.heard = false;
        self.opening_since = Some(std::time::Instant::now());
    }

    /// Stops on song `index` after songs failed in a row: nothing of the song before it stays
    /// loaded, so Play tries `index` again instead of resuming the old song.
    pub fn stop_at(&mut self, index: usize) {
        self.queue.set_playing(index);
        self.forget_queued();
        self.next_file = None;
        self.playing_file = None;
        self.heard = false;
        self.opening_since = None;
        if let Some(mixer) = &mut self.mixer {
            mixer.stop();
        }
    }

    /// Passes over song `index`, which could not be played, and returns the one after it: the
    /// first again only with repeat all, never the same one.
    pub fn skip_failed(&mut self, index: usize) -> Option<usize> {
        self.queue.set_playing(index);
        self.queue
            .next(self.repeat == Repeat::All)
            .filter(|&next| next != index)
    }

    /// The song being downloaded to play, while it is.
    pub fn loading_track(&self) -> Option<&SearchTrack> {
        let id = self.loading.as_deref()?;
        (0..)
            .map_while(|index| self.queue.get(index))
            .find(|track| track.id == id)
    }

    /// Whether a YouTube song is (or was last) playing.
    pub fn is_active(&self) -> bool {
        self.queue.playing().is_some()
    }

    /// The YouTube song that is playing.
    pub fn playing_track(&self) -> Option<&SearchTrack> {
        self.queue.playing_track()
    }

    /// The index of the song that is playing, to play it again.
    pub fn playing_index(&self) -> Option<usize> {
        self.queue.playing()
    }

    /// Play pressed while nothing plays: downloads again a song that has been downloading
    /// for too long (its download may be lost), or starts the current song over when mpv has
    /// nothing loaded. `None` when Play can just resume.
    pub fn restart_if_stuck(&mut self, now: std::time::Instant) -> Option<Task<Message>> {
        if self.loading.is_some() {
            let (index, since) = self.loading_started?;
            if now.saturating_duration_since(since) < STALLED {
                return None;
            }
            playback_log::note(format!("play pressed: downloading #{index} again"));
            return Some(self.play(index));
        }
        let index = self.queue.playing()?;
        if !self.mixer.as_ref().is_some_and(Mixer::is_idle) {
            return None;
        }
        playback_log::note(format!(
            "play pressed: nothing loaded, starting #{index} again"
        ));
        Some(self.play(index))
    }

    /// Pauses or resumes the audio.
    pub fn set_paused(&mut self, paused: bool) {
        // While a new song downloads, the old one stays paused; the new one starts by itself,
        // paused if pause was pressed meanwhile.
        if self.loading.is_some() {
            playback_log::note(format!("paused {paused} while loading {:?}", self.loading));
            self.held = paused;
            return;
        }
        if let Some(mixer) = &mut self.mixer {
            mixer.set_paused(paused);
        }
    }

    /// Sets the volume, from 0 to 100.
    pub fn set_volume(&mut self, volume: f32) {
        if let Some(mixer) = &mut self.mixer {
            mixer.set_volume(volume);
        }
    }

    /// Jumps to `seconds` into the song.
    pub fn seek(&mut self, seconds: f64) {
        if let Some(mixer) = &mut self.mixer {
            mixer.seek(seconds);
        }
    }

    /// Asks mpv where it is.
    pub fn poll(&mut self) -> Poll {
        let Some(mixer) = &self.mixer else {
            return Poll::Waiting;
        };
        // The paused song's position must not show under the one being downloaded.
        if self.loading.is_some() {
            return Poll::Waiting;
        }
        if let Some(position) = mixer.position() {
            self.heard = true;
            self.opening_since = None;
            return Poll::Position(position as u32);
        }
        if not_opened(
            self.opening_since,
            mixer.is_idle(),
            std::time::Instant::now(),
        ) {
            playback_log::note("mpv could not open the file");
            self.opening_since = None;
            return Poll::NotOpened;
        }
        if self.heard && mixer.is_idle() {
            playback_log::note("finished");
            self.heard = false;
            return Poll::Finished;
        }
        Poll::Waiting
    }

    /// The format of the playing song, like "OPUS 152".
    pub fn format_label(&self) -> Option<String> {
        self.mixer.as_ref()?.format_label()
    }

    /// Milliseconds into the playing song, for keeping lyrics in sync between ticks.
    pub fn position_ms(&self) -> Option<u32> {
        if self.loading.is_some() {
            return None;
        }
        let seconds = self.mixer.as_ref()?.position()?;
        Some((seconds * 1000.0) as u32)
    }

    /// The length of the playing song according to mpv, for lists that come without durations.
    pub fn duration(&self) -> Option<u32> {
        let seconds = self.mixer.as_ref()?.duration()?;
        (seconds > 0.0).then_some(seconds as u32)
    }

    /// The song after the one that is playing; with `wrap`, the first after the last.
    pub fn next_index(&self, wrap: bool) -> Option<usize> {
        self.queue.next(wrap)
    }

    /// The song before the one that is playing; with `wrap`, the last before the first.
    pub fn previous_index(&self, wrap: bool) -> Option<usize> {
        self.queue.previous(wrap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_settings::AudioSettings;

    fn track(id: &str) -> SearchTrack {
        SearchTrack {
            artists: Vec::new(),
            id: id.to_string(),
            title: id.to_string(),
            artist: String::new(),
            album: String::new(),
            duration: 200,
            cover_url: None,
            entry: None,
        }
    }

    #[test]
    fn only_the_last_answers_show() {
        let mut online = Online::new(&AudioSettings::default());
        online.searches = 2;
        let old = crate::youtube::SearchPage {
            songs: vec![track("a")],
            ..Default::default()
        };
        let _ = online.search_finished(1, Ok(old));
        assert!(online.page.songs.is_empty(), "an older search is dropped");
        let _ = online.search_finished(2, Ok(Default::default()));
        assert_eq!(online.status, crate::search::Status::Done);

        online.opening = Some("B".to_string());
        assert!(!online.take_opening("A"), "A was left for B");
        assert!(online.take_opening("B"));
        assert!(!online.take_opening("B"), "only once");
    }

    #[test]
    fn a_late_download_is_not_kept_as_the_next_song() {
        let mut online = Online::new(&AudioSettings::default());
        online.queue.replace(
            vec![track("a"), track("b"), track("c")],
            0,
            false,
            &mut fastrand::Rng::with_seed(1),
        );
        online.queue.set_playing(0);
        let song = |name: &str| crate::silence::SongFile {
            path: std::path::PathBuf::from(name),
            trim: Default::default(),
        };
        online.prefetched("c".to_string(), Ok(song("c.webm")));
        assert!(online.next_file.is_none(), "c is not next");
        online.prefetched("b".to_string(), Ok(song("b.webm")));
        assert_eq!(
            online.next_file.as_ref().map(|(id, _)| id.as_str()),
            Some("b")
        );
    }

    #[test]
    fn a_downloading_song_shows_and_hides_the_old_position() {
        let mut online = Online::new(&AudioSettings::default());
        online.queue.replace(
            vec![track("a"), track("b")],
            0,
            false,
            &mut fastrand::Rng::with_seed(1),
        );
        assert!(online.loading_track().is_none());
        online.loading = Some("b".to_string());
        assert_eq!(
            online.loading_track().map(|track| track.id.as_str()),
            Some("b")
        );
        assert!(matches!(online.poll(), Poll::Waiting));
        assert_eq!(online.position_ms(), None);
    }

    #[test]
    fn play_downloads_again_a_song_that_never_came() {
        let mut online = Online::new(&AudioSettings::default());
        online.queue.replace(
            vec![track("a"), track("b")],
            0,
            false,
            &mut fastrand::Rng::with_seed(1),
        );
        let _ = online.play(1);
        let (index, since) = online.loading_started.expect("downloading");
        assert_eq!(index, 1);
        assert!(
            online.restart_if_stuck(since).is_none(),
            "a download that just started is left alone"
        );
        assert!(online.restart_if_stuck(since + STALLED).is_some());
        assert_eq!(online.loading.as_deref(), Some("b"));
        let (_, again) = online.loading_started.expect("downloading again");
        assert!(again >= since);
    }

    #[test]
    fn play_just_resumes_when_nothing_is_stuck() {
        let mut online = Online::new(&AudioSettings::default());
        assert!(online.restart_if_stuck(std::time::Instant::now()).is_none());
    }

    #[test]
    fn pausing_while_a_song_downloads_starts_it_paused() {
        let mut online = Online::new(&AudioSettings::default());
        let _ = online.play_queue(vec![track("a"), track("b")], 0);
        online.set_paused(true);
        assert!(online.held());
        online.set_paused(false);
        assert!(!online.held(), "play pressed again before it came");
        online.set_paused(true);
        let _ = online.play(1);
        assert!(!online.held(), "picking a song plays it");
    }

    #[test]
    fn a_file_mpv_never_opened_counts_as_failed() {
        let since = std::time::Instant::now();
        let later = since + NOT_OPENED_AFTER;
        assert!(not_opened(Some(since), true, later));
        assert!(!not_opened(Some(since), true, since), "still opening");
        assert!(!not_opened(Some(since), false, later), "it is loaded");
        assert!(!not_opened(None, true, later), "it played and ended");
    }
}
