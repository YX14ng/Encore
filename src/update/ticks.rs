//! What happens every second and every frame while a song plays, and the answers about the
//! song playing (its lyrics, its parts to skip).

use std::time::Instant;

use crate::App;
use crate::effect::Effect;
use crate::lyrics::Lyrics;
use crate::online::Poll;
use crate::queue::Repeat;
use crate::sponsorblock::Segment;

impl App {
    /// The one-second tick: the next song when a crossfade starts, the position, the song's
    /// end, scrobbling and following a Listen Together host.
    pub(super) fn tick(&mut self, now: Instant) -> Effect {
        self.window.now = now;
        let mut scrobble = Effect::none();
        if self.playback.is_playing
            && self.sound.settings.repeat != Repeat::One
            && let Some((track, prefetch)) = self.online.crossfade(
                self.sound.settings.crossfade,
                self.sound.settings.speed,
                self.sound.settings.repeat == Repeat::All,
            )
        {
            let started = self.song_started(track);
            return Effect::batch([prefetch, started]);
        }
        if let Some(started) = self.went_on() {
            return started;
        }
        if self.online.is_active() {
            match self.online.poll() {
                Poll::Position(seconds) => {
                    self.playback.elapsed = seconds;
                    if self.sound.format.is_none() {
                        self.sound.format = self.online.format_label();
                    }
                    if self.playback.duration == 0 {
                        self.playback.duration = self.online.duration().unwrap_or(0);
                    }
                    if self.plugins.lastfm {
                        scrobble = self.lastfm.progress(seconds);
                    }
                    self.skip_offtopic();
                }
                Poll::Finished => return self.song_finished(),
                Poll::NotOpened => return self.song_not_opened(),
                Poll::Waiting => {}
            }
        } else if self.sampling() {
            self.playback.tick();
        }
        self.follow_lyrics();
        Effect::batch([scrobble, self.follow_host()])
    }

    /// A frame: the lyrics, the fade, the video and the visualizer move on between ticks.
    pub(super) fn frame(&mut self, now: Instant) -> Effect {
        self.window.now = now;
        self.step_lyrics_browse();
        // Keep the lyrics on the beat between the one-second ticks.
        if self.online.is_active() && self.playback.is_playing {
            if let Some(started) = self.went_on() {
                return started;
            }
            self.online.step_fade();
            self.follow_lyrics();
            self.video_step();
        }
        if self.immersive && self.plugins.visualizer {
            let playing = self.playback.is_playing && self.online.is_active();
            let position = self.online.position_ms().filter(|_| playing);
            self.visualizer
                .step(position.map(|millis| f64::from(millis) / 1000.0));
        }
        Effect::none()
    }

    /// The lyrics of song `id`, kept if it still plays.
    pub(super) fn lyrics_loaded(&mut self, id: &str, lyrics: Lyrics) {
        if self
            .online
            .playing_track()
            .is_some_and(|track| track.id == id)
        {
            self.words.lyrics = lyrics;
            self.romanize_lyrics();
            self.translate_lyrics();
            self.follow_lyrics();
        }
    }

    /// The parts of song `id` to skip, kept if it still plays.
    pub(super) fn segments_loaded(&mut self, id: String, segments: Vec<Segment>) {
        // A late answer about the song before must not replace this song's parts.
        if self
            .online
            .playing_track()
            .is_some_and(|track| track.id == id)
        {
            self.skip_segments = Some((id, segments));
            self.skip_offtopic();
        }
    }
}
