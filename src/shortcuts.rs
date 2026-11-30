//! The player's keyboard shortcuts: ↑ and ↓ turn the volume by the mouse wheel's step, ← and →
//! go back or forward five seconds, and Space plays or pauses. Keys a text field takes (← and
//! → while typing a search) never reach them, and while search suggestions show, ↑ and ↓ go
//! through those instead. ↑ and ↓ leave the volume alone while a text field has the focus.

use iced::advanced::widget::operation::{Focusable, Operation, Outcome};
use iced::advanced::widget::{Id, operate};
use iced::keyboard::{self, Key, key::Named};
use iced::{Rectangle, Task};

use crate::{App, Message, volume};

/// How far ← and → jump.
const SEEK_SECONDS: f32 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    VolumeUp,
    VolumeDown,
    Back,
    Forward,
    PlayPause,
    /// ↑ or ↓ with no text field focused: turns the volume this many notches.
    Volume(i32),
}

/// The shortcut of a key press with no modifier held, if it is one.
pub fn from_key(event: keyboard::Event) -> Option<Message> {
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    if !modifiers.is_empty() {
        return None;
    }
    let shortcut = match key {
        Key::Named(Named::ArrowUp) => Shortcut::VolumeUp,
        Key::Named(Named::ArrowDown) => Shortcut::VolumeDown,
        Key::Named(Named::ArrowLeft) => Shortcut::Back,
        Key::Named(Named::ArrowRight) => Shortcut::Forward,
        Key::Named(Named::Space) => Shortcut::PlayPause,
        _ => return None,
    };
    Some(Message::Shortcut(shortcut))
}

impl App {
    pub(crate) fn shortcut(&mut self, shortcut: Shortcut) -> Task<Message> {
        match shortcut {
            Shortcut::VolumeUp if self.online.step_suggestion(-1) => {}
            Shortcut::VolumeDown if self.online.step_suggestion(1) => {}
            Shortcut::VolumeUp => return volume_unless_typing(1),
            Shortcut::VolumeDown => return volume_unless_typing(-1),
            Shortcut::Volume(notches) => self.step_volume(notches),
            Shortcut::Back => self.jump(-SEEK_SECONDS),
            Shortcut::Forward => self.jump(SEEK_SECONDS),
            Shortcut::PlayPause => return self.handle(Message::TogglePlay),
        }
        Task::none()
    }

    /// Turns the volume `notches` steps of the wheel's step, unmuting it.
    pub(crate) fn step_volume(&mut self, notches: i32) {
        if notches == 0 {
            return;
        }
        let from = self.audio_settings.effective_volume();
        let volume = volume::stepped(from, notches, self.audio_settings.volume_step);
        self.audio_settings.volume = volume;
        self.audio_settings.muted = false;
        self.online.set_volume(volume);
        self.audio_settings.save();
    }

    /// Goes `seconds` back or forward in the song, staying inside it.
    fn jump(&mut self, seconds: f32) {
        if !self.has_song() {
            return;
        }
        let at = self.position_ms() as f32 / 1000.0 + seconds;
        let end = match self.playback.duration {
            0 => f32::MAX,
            // Short of the very end, so the song does not end by the jump alone.
            duration => (duration as f32 - 1.0).max(0.0),
        };
        self.seek(at.clamp(0.0, end));
    }
}

/// Turns the volume `notches` notches, unless a text field has the focus: there ↑ and ↓ belong
/// to the typing (a text field lets them through, as it has no use for them).
fn volume_unless_typing(notches: i32) -> Task<Message> {
    operate(AnyFocused(false)).then(move |typing| {
        if typing {
            Task::none()
        } else {
            Task::done(Message::Shortcut(Shortcut::Volume(notches)))
        }
    })
}

/// Whether any widget has the focus, with an id or not.
struct AnyFocused(bool);

impl Operation<bool> for AnyFocused {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<bool>)) {
        operate(self);
    }

    fn focusable(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
        self.0 |= state.is_focused();
    }

    fn finish(&self) -> Outcome<bool> {
        Outcome::Some(self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: Key, modifiers: keyboard::Modifiers) -> keyboard::Event {
        keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        }
    }

    #[test]
    fn the_arrows_and_space_are_shortcuts_without_modifiers() {
        let plain = keyboard::Modifiers::empty();
        assert!(matches!(
            from_key(press(Key::Named(Named::ArrowUp), plain)),
            Some(Message::Shortcut(Shortcut::VolumeUp))
        ));
        assert!(matches!(
            from_key(press(Key::Named(Named::ArrowLeft), plain)),
            Some(Message::Shortcut(Shortcut::Back))
        ));
        assert!(matches!(
            from_key(press(Key::Named(Named::Space), plain)),
            Some(Message::Shortcut(Shortcut::PlayPause))
        ));
        assert!(from_key(press(Key::Named(Named::ArrowUp), keyboard::Modifiers::CTRL)).is_none());
        assert!(from_key(press(Key::Character("a".into()), plain)).is_none());
    }

    #[test]
    fn the_shortcuts_turn_the_volume_and_jump_through_the_song() {
        let mut app = App::new();
        app.audio_settings.volume = 50.0;
        app.audio_settings.volume_step = 5;
        // ↑ first asks the window whether a text field has the focus.
        assert_eq!(app.shortcut(Shortcut::VolumeUp).units(), 1);
        assert_eq!(app.audio_settings.volume, 50.0);
        let _ = app.shortcut(Shortcut::Volume(1));
        assert_eq!(app.audio_settings.volume, 55.0);
        let _ = app.shortcut(Shortcut::Volume(-2));
        assert_eq!(app.audio_settings.volume, 45.0);

        // Tests start on a sample song, which keeps its time on the clock.
        app.playback.elapsed = 20;
        app.playback.duration = 200;
        let _ = app.shortcut(Shortcut::Forward);
        assert_eq!(app.playback.elapsed, 25);
        app.playback.elapsed = 3;
        let _ = app.shortcut(Shortcut::Back);
        assert_eq!(app.playback.elapsed, 0, "never before the start");
        app.playback.elapsed = 197;
        let _ = app.shortcut(Shortcut::Forward);
        assert_eq!(app.playback.elapsed, 199, "never past the end");
    }

    #[test]
    fn while_suggestions_show_the_arrows_pick_one_instead_of_the_volume() {
        let mut app = App::new();
        app.audio_settings.volume = 50.0;
        let _ = app.handle(Message::SearchChanged("ad".to_string()));
        // The answer to the request that typing made (the first one).
        let _ = app.handle(Message::SuggestionsLoaded(
            1,
            Ok(vec!["ado".to_string(), "adele".to_string()]),
        ));
        let _ = app.shortcut(Shortcut::VolumeDown);
        let _ = app.shortcut(Shortcut::VolumeDown);
        assert_eq!(app.online.query, "adele");
        assert_eq!(app.online.highlighted_suggestion(), Some(1));
        let _ = app.shortcut(Shortcut::VolumeUp);
        assert_eq!(app.online.query, "ado");
        assert_eq!(app.audio_settings.volume, 50.0, "the volume stays");

        // Enter searches for the one picked, and the suggestions go away.
        let _ = app.handle(Message::Search);
        assert_eq!(app.online.query, "ado");
        assert!(app.online.suggestions().is_empty());
        assert_eq!(
            app.shortcut(Shortcut::VolumeUp).units(),
            1,
            "the arrows go back to the volume, unless a field has the focus"
        );
    }

    struct Field(bool);

    impl Focusable for Field {
        fn is_focused(&self) -> bool {
            self.0
        }
        fn focus(&mut self) {}
        fn unfocus(&mut self) {}
    }

    #[test]
    fn a_focused_field_is_found_with_or_without_an_id() {
        let mut look = AnyFocused(false);
        look.focusable(None, Rectangle::default(), &mut Field(false));
        assert!(matches!(look.finish(), Outcome::Some(false)));
        look.focusable(None, Rectangle::default(), &mut Field(true));
        look.focusable(None, Rectangle::default(), &mut Field(false));
        assert!(matches!(look.finish(), Outcome::Some(true)));
    }
}
