//! Playing and pausing, the volume, shuffle and repeat, the media keys and the audio screen's
//! settings.

use crate::audio_settings::AudioChange;
use crate::effect::Effect;
use crate::media_keys::MediaKey;
use crate::{App, Message};

impl App {
    /// Plays or pauses; a song that never started (or nothing loaded) starts again instead.
    pub(super) fn toggle_play(&mut self) -> Effect {
        if let Some(restart) = self.online.restart_if_stuck(self.window.now) {
            return restart;
        }
        self.playback.toggle();
        if self.online.is_active() || self.online.is_loading() {
            self.online.set_paused(!self.playback.is_playing);
        }
        Effect::none()
    }

    /// A key of the keyboard's or the desktop's media controls.
    pub(super) fn media_key(&mut self, key: MediaKey) -> Effect {
        let playing = self.playback.is_playing;
        match key {
            // Through the message, which does nothing before a song is picked.
            MediaKey::Toggle => self.handle(Message::TogglePlay),
            MediaKey::Play if !playing => self.handle(Message::TogglePlay),
            MediaKey::Pause if playing => self.handle(Message::TogglePlay),
            MediaKey::Next => self.handle(Message::Next),
            MediaKey::Previous => self.handle(Message::Previous),
            MediaKey::Raise => Effect::Window(crate::effect::WindowOp::Raise),
            MediaKey::Play | MediaKey::Pause => Effect::none(),
        }
    }

    pub(super) fn volume_changed(&mut self, volume: f32) {
        self.sound.settings.volume = volume;
        self.sound.settings.muted = false;
        self.online.set_volume(volume);
    }

    pub(super) fn toggle_mute(&mut self) {
        self.sound.settings.muted = !self.sound.settings.muted;
        self.online
            .set_volume(self.sound.settings.effective_volume());
        self.sound.settings.save();
    }

    pub(super) fn toggle_shuffle(&mut self) -> Effect {
        self.sound.settings.shuffle = !self.sound.settings.shuffle;
        self.sound.settings.save();
        self.online.set_shuffle(self.sound.settings.shuffle)
    }

    pub(super) fn cycle_repeat(&mut self) -> Effect {
        self.sound.settings.repeat = self.sound.settings.repeat.next();
        self.sound.settings.save();
        self.online.set_repeat(self.sound.settings.repeat)
    }

    pub(super) fn toggle_autoplay(&mut self) -> Effect {
        self.sound.settings.autoplay = !self.sound.settings.autoplay;
        self.sound.settings.save();
        self.online.set_autoplay(self.sound.settings.autoplay)
    }

    /// A setting of the audio screen moved.
    pub(super) fn audio_changed(&mut self, change: AudioChange) {
        if self.sound.settings.change(change) {
            self.apply_audio();
        } else if let AudioChange::Speed(_) = change {
            // Speed is cheap to change, so it follows the slider while dragging; it is
            // saved once the slider is let go.
            self.sound.error = self.online.apply_audio(&self.sound.settings).err();
        }
    }

    /// Plays through `device`, or the system's default.
    pub(super) fn audio_output(&mut self, device: Option<String>) {
        self.sound.settings.output = device;
        self.sound.devices = self.online.audio_devices();
        self.apply_audio();
    }

    /// Applies the audio screen's settings to mpv and saves them.
    pub(super) fn apply_audio(&mut self) {
        self.sound.error = self.online.apply_audio(&self.sound.settings).err();
        self.sound.settings.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effect::WindowOp;

    #[test]
    fn an_encore_started_while_this_one_runs_gets_this_ones_window_shown() {
        let mut app = App::starting();
        let effect = app.media_key(MediaKey::Raise);
        assert!(matches!(effect, Effect::Window(WindowOp::Raise)));
        assert!(!app.playback.is_playing, "and nothing else changes");
    }
}
