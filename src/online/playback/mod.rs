//! Playing songs: the queue, autoplay's similar songs, and mpv through the mixer. Downloading
//! the songs ahead is in `ahead.rs`.

use crate::effect::Effect;
use rust_i18n::t;

use super::{Online, Poll};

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
    Started(SearchTrack, Effect),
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
    pub fn play_top(&mut self) -> (bool, Effect) {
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
            None => (false, Effect::none()),
        }
    }

    /// Replaces the queue with `tracks` and plays song `index`; with shuffle on, the rest play
    /// in random order.
    pub fn play_queue(&mut self, tracks: Vec<SearchTrack>, index: usize) -> Effect {
        // The open collection's songs: the pages of it that load later join the queue.
        let source = self
            .collection
            .as_ref()
            .filter(|collection| collection.tracks == tracks)
            .map(|collection| collection.id.clone());
        self.queue
            .replace(tracks, index, self.shuffle, &mut self.rng);
        // Another queue: what was passed over in the one before says nothing about it.
        self.passed_over.clear();
        if let Some(id) = source {
            self.queue.set_source(&id);
        }
        self.play(index)
    }

    /// Plays all of `tracks` (an album's or playlist's Play button): from the first song, or
    /// with shuffle on (`shuffle` turns it on) from a random one, so no song always starts.
    pub fn play_all(&mut self, tracks: Vec<SearchTrack>, shuffle: bool) -> Effect {
        self.shuffle |= shuffle;
        let first = crate::queue::first_song(tracks.len(), self.shuffle, &mut self.rng);
        self.play_queue(tracks, first)
    }

    /// Adds `track` at the end of the queue, or plays it when nothing is queued.
    pub fn add_to_queue(&mut self, track: SearchTrack) -> Effect {
        if self.current_index().is_none() {
            return self.play_queue(vec![track], 0);
        }
        self.queue.add(track);
        self.prefetch_next()
    }

    /// Puts `track` right after the song playing, or plays it when nothing is queued.
    pub fn play_next(&mut self, track: SearchTrack) -> Effect {
        let Some(current) = self.current_index() else {
            return self.play_queue(vec![track], 0);
        };
        let index = self.queue.add(track);
        self.queue.play_after(index, current);
        self.prefetch_next()
    }

    /// The song the queue is at: the one on its way, which is the one that plays next
    /// whatever plays now, else the one playing. A new queue has neither a moment: its first
    /// song still downloads, and it is a queue all the same.
    fn current_index(&self) -> Option<usize> {
        let loading = self.loading_started.filter(|_| self.loading.is_some());
        loading
            .map(|(index, _)| index)
            // Taken out of the queue while it downloads, it is no place to put a song after.
            .filter(|&index| self.queue.is_queued(index))
            .or_else(|| self.queue.playing())
    }

    /// Whether a song is downloading to play.
    pub fn is_loading(&self) -> bool {
        self.loading.is_some()
    }

    /// Plays `track` followed by the similar songs YouTube found for it, in their order.
    pub fn play_radio(&mut self, track: SearchTrack, songs: Vec<SearchTrack>) -> Effect {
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
    pub fn queue_play_next(&mut self, index: usize) -> Effect {
        if let Some(current) = self.current_index() {
            self.queue.play_after(index, current);
        }
        self.prefetch_next()
    }

    /// Takes song `index` out of the queue.
    pub fn queue_remove(&mut self, index: usize) -> Effect {
        self.queue.remove(index);
        // Taking out the last song lets autoplay ask again for similar songs.
        self.radio_for = None;
        self.prefetch_next()
    }

    /// Takes every song after the current one out of the queue.
    pub fn queue_clear(&mut self) -> Effect {
        self.queue.clear_upcoming();
        self.next_file = None;
        // With autoplay on, similar songs take the cleared ones' place.
        self.radio_for = None;
        self.prefetch_next()
    }

    /// The queue, for the queue panel.
    /// Downloads the covers of the song loading or playing and of the songs up next that the
    /// queue panel shows first; covers asked for before are not asked again.
    pub fn fetch_queue_covers(&mut self) -> Effect {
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
            Effect::none()
        } else {
            self.fetch_images(urls)
        }
    }

    pub fn queue(&self) -> &Queue {
        &self.queue
    }

    /// Turns shuffle on or off for the queue and the queues to come, and downloads the song
    /// that now plays next.
    pub fn set_shuffle(&mut self, shuffle: bool) -> Effect {
        self.shuffle = shuffle;
        self.queue.set_shuffle(shuffle, &mut self.rng);
        self.prefetch_next()
    }

    /// Changes the repeat mode, and with it the song that comes next.
    pub fn set_repeat(&mut self, repeat: Repeat) -> Effect {
        self.repeat = repeat;
        self.prefetch_next()
    }

    /// Turns autoplay on or off. On, it fills the queue if it is running out.
    pub fn set_autoplay(&mut self, autoplay: bool) -> Effect {
        self.autoplay = autoplay;
        self.prefetch_next()
    }

    /// Whether autoplay is on, for the queue panel.
    pub fn autoplay(&self) -> bool {
        self.autoplay
    }

    /// Asks for songs like the one playing when nothing comes after it, once per song.
    pub(super) fn fill_from_radio(&mut self) -> Effect {
        let Some(seed) = self.queue.playing_track().map(|track| track.id.clone()) else {
            return Effect::none();
        };
        if !self.autoplay || self.radio_for.as_deref() == Some(seed.as_str()) {
            return Effect::none();
        }
        let Some(client) = self.client.clone() else {
            return Effect::none();
        };
        self.radio_for = Some(seed.clone());
        Effect::perform(youtube::radio(client, seed.clone()), move |songs| {
            Message::RadioLoaded(seed.clone(), songs)
        })
    }

    /// Adds autoplay's similar songs, if the queue still runs out, and downloads the next one.
    /// A failed request only means the queue ends; it is asked again on the next song.
    pub fn radio_loaded(
        &mut self,
        seed: String,
        songs: Result<Vec<SearchTrack>, String>,
    ) -> Effect {
        let Ok(songs) = songs else {
            if self.radio_for.as_deref() == Some(seed.as_str()) {
                self.radio_for = None;
            }
            return Effect::none();
        };
        // Songs like one that is not playing anymore belong to another queue.
        let playing = self.queue.playing_track().map(|track| track.id.as_str());
        let late = self.radio_for.as_deref() != Some(seed.as_str()) || playing != Some(&seed);
        if late || !self.autoplay || !self.is_active() || self.following().is_some() {
            return Effect::none();
        }
        self.queue.add_suggested(songs);
        // The song may have ended while the radio loaded, or be a disliked one left on only
        // because nothing came after it; then the first similar one plays.
        let idle = self.mixer.as_ref().is_some_and(Mixer::is_idle);
        let ended = self.loading.is_none() && (idle || self.waits_for_more);
        match self.following() {
            Some(next) if ended => self.play(next),
            _ => self.prefetch_next(),
        }
    }

    /// The sound outputs that can be picked, asked of mpv now.
    pub fn audio_devices(&self) -> Vec<crate::audio::Device> {
        self.mixer.as_ref().map(Mixer::devices).unwrap_or_default()
    }

    /// Where songs are downloaded from: the chosen quality, with the session when signed in.
    /// With Premium the session has no ads, and so no wait for one before the download.
    pub(super) fn source(&self) -> download::Source {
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
    pub fn play(&mut self, index: usize) -> Effect {
        let Some(id) = self.queue.get(index).map(|track| track.id.clone()) else {
            return Effect::none();
        };
        self.error = None;
        playback_log::note(format!("play {id} (#{index})"));
        self.loading = Some(id.clone());
        self.loading_started = Some((index, std::time::Instant::now()));
        self.held = false;
        self.waits_for_more = false;
        // The song playing now must not go on into the queued one while this one downloads,
        // nor keep playing under the new song's name.
        self.forget_queued();
        if let Some(mixer) = &mut self.mixer {
            mixer.set_paused(true);
        }
        Effect::perform(
            silence::song_file(id.clone(), self.source(), self.skip_silence),
            move |song| Message::AudioReady(index, id, song),
        )
    }

    /// Starts the downloaded file of song `id`, which was at `index` of the queue. Returns the
    /// song that started, and prefetches the next one.
    pub fn audio_ready(&mut self, index: usize, id: &str, song: Result<SongFile, String>) -> Ready {
        let Some(track) = self.queue.get(index) else {
            playback_log::note(format!("ready #{index} ignored: not in the queue"));
            return Ready::Ignored;
        };
        // The queue may have been replaced meanwhile, with another song at the same place.
        if track.id != id || self.loading.as_deref() != Some(id) {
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
    pub(super) fn opening(&mut self) {
        self.heard = false;
        self.opening_since = Some(std::time::Instant::now());
    }

    /// Stops on song `index` after songs failed in a row: nothing of the song before it stays
    /// loaded, so Play tries `index` again instead of resuming the old song.
    pub fn stop_at(&mut self, index: usize) {
        self.queue.set_playing(index);
        self.passed_over.clear();
        self.waits_for_more = false;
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
    pub fn restart_if_stuck(&mut self, now: std::time::Instant) -> Option<Effect> {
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
        if !paused {
            // Played by hand, a song left on for want of another is heard out.
            self.waits_for_more = false;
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
mod tests;
