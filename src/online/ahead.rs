//! The songs ahead of the one playing: the next one downloaded and queued in mpv so it follows
//! with no gap (or fades in), and the two after it downloaded ahead.

use super::Online;
use crate::Message;
use crate::download;
use crate::effect::Effect;
use crate::mixer::Mixer;
use crate::playback_log;
use crate::queue::Repeat;
use crate::silence::{self, SongFile};
use crate::youtube::SearchTrack;

/// How many songs after the next one are downloaded ahead.
const WARM_AHEAD: usize = 2;

impl Online {
    /// The song that comes after the current one: itself with repeat one, and the first one
    /// after the last with repeat all.
    pub(super) fn following(&self) -> Option<usize> {
        match self.repeat {
            Repeat::One => self.queue.playing(),
            Repeat::All => self.queue.next(true),
            Repeat::Off => self.queue.next(false),
        }
    }

    /// Forgets the song queued in mpv and downloads the one that now comes next, so it can
    /// follow with no gap (or fade in).
    pub(super) fn prefetch_next(&mut self) -> Effect {
        self.forget_queued();
        if self.following().is_none() {
            return self.fill_from_radio();
        }
        let next = self
            .following()
            .and_then(|next| self.queue.get(next))
            .map_or_else(Effect::none, |next| {
                let id = next.id.clone();
                Effect::perform(
                    silence::song_file(id.clone(), self.source(), self.skip_silence),
                    move |song| Message::Prefetched(id.clone(), song),
                )
            });
        Effect::batch([next, self.warm_up()])
    }

    /// Downloads the songs after the next one into the cache, so skipping ahead does not wait
    /// for YouTube (which holds every new download back for several seconds).
    fn warm_up(&mut self) -> Effect {
        if self.repeat == Repeat::One {
            return Effect::none();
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
        Effect::batch(ids.into_iter().map(|id| {
            Effect::perform(download::audio(id.clone(), source.clone()), move |_| {
                Message::WarmedUp(id.clone())
            })
        }))
    }

    /// A song downloaded ahead finished (or failed: it is tried again when it comes up).
    pub fn warmed_up(&mut self, id: &str) {
        self.warming.remove(id);
    }

    pub(super) fn forget_queued(&mut self) {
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
    pub fn went_on(&mut self) -> Option<(SearchTrack, Effect)> {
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
    ) -> Option<(SearchTrack, Effect)> {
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

    /// Whether two songs are crossfading, which needs its volumes set many times a second.
    pub fn is_fading(&self) -> bool {
        self.mixer.as_ref().is_some_and(Mixer::is_fading)
    }

    /// Moves a running crossfade along.
    pub fn step_fade(&mut self) {
        if let Some(mixer) = &mut self.mixer {
            mixer.step();
        }
    }
}
