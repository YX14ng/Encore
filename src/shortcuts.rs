//! The player's keyboard shortcuts: ↑ and ↓ turn the volume by the mouse wheel's step, ← and →
//! go back or forward five seconds, Space plays or pauses, Ctrl+→ and Ctrl+← go to the next or
//! previous song, M mutes, F11 goes full screen, Ctrl+F and / go to the search box, and Tab and
//! Shift+Tab move between text fields. Keys a text field takes (← and → or letters while typing
//! a search) never reach them, and while search suggestions show, ↑ and ↓ go through those
//! instead. ↑ and ↓ leave the volume alone while a text field has the focus.

use crate::effect::{Effect, Focus};
use iced::keyboard::{self, Key, Modifiers, key::Named};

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
    Next,
    Previous,
    Mute,
    FullScreen,
    FocusSearch,
    FocusNext,
    FocusPrevious,
}

/// The shortcut of a key press, if it is one.
pub fn from_key(event: keyboard::Event) -> Option<Message> {
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    let shortcut = if modifiers.is_empty() {
        plain(&key)?
    } else if modifiers == Modifiers::CTRL {
        with_ctrl(&key)?
    } else if modifiers == Modifiers::SHIFT {
        with_shift(&key)?
    } else {
        return None;
    };
    Some(Message::Shortcut(shortcut))
}

fn plain(key: &Key) -> Option<Shortcut> {
    let shortcut = match key.as_ref() {
        Key::Named(Named::ArrowUp) => Shortcut::VolumeUp,
        Key::Named(Named::ArrowDown) => Shortcut::VolumeDown,
        Key::Named(Named::ArrowLeft) => Shortcut::Back,
        Key::Named(Named::ArrowRight) => Shortcut::Forward,
        Key::Named(Named::Space) => Shortcut::PlayPause,
        Key::Named(Named::F11) => Shortcut::FullScreen,
        Key::Named(Named::Tab) => Shortcut::FocusNext,
        Key::Character("/") => Shortcut::FocusSearch,
        Key::Character(letter) if letter.eq_ignore_ascii_case("m") => Shortcut::Mute,
        _ => return None,
    };
    Some(shortcut)
}

fn with_ctrl(key: &Key) -> Option<Shortcut> {
    let shortcut = match key.as_ref() {
        Key::Named(Named::ArrowRight) => Shortcut::Next,
        Key::Named(Named::ArrowLeft) => Shortcut::Previous,
        Key::Character(letter) if letter.eq_ignore_ascii_case("f") => Shortcut::FocusSearch,
        _ => return None,
    };
    Some(shortcut)
}

/// Shift+Tab, and / where the keyboard needs Shift for it (German, Spanish).
fn with_shift(key: &Key) -> Option<Shortcut> {
    match key.as_ref() {
        Key::Named(Named::Tab) => Some(Shortcut::FocusPrevious),
        Key::Character("/") => Some(Shortcut::FocusSearch),
        _ => None,
    }
}

impl App {
    pub(crate) fn shortcut(&mut self, shortcut: Shortcut) -> Effect {
        match shortcut {
            Shortcut::VolumeUp if self.online.step_suggestion(-1) => {}
            Shortcut::VolumeDown if self.online.step_suggestion(1) => {}
            Shortcut::VolumeUp => return volume_unless_typing(1),
            Shortcut::VolumeDown => return volume_unless_typing(-1),
            Shortcut::Volume(notches) => self.step_volume(notches),
            Shortcut::Back => self.jump(-SEEK_SECONDS),
            Shortcut::Forward => self.jump(SEEK_SECONDS),
            Shortcut::PlayPause => return self.handle(Message::TogglePlay),
            Shortcut::Next => return self.handle(Message::Next),
            Shortcut::Previous => return self.handle(Message::Previous),
            Shortcut::Mute => return self.handle(Message::ToggleMute),
            Shortcut::FullScreen => return self.handle(Message::ToggleImmersive),
            Shortcut::FocusSearch => {
                // The search box is in the sidebar.
                self.show_sidebar = true;
                return Effect::Focus(Focus::Search);
            }
            Shortcut::FocusNext => return Effect::Focus(Focus::Next),
            Shortcut::FocusPrevious => return Effect::Focus(Focus::Previous),
        }
        Effect::none()
    }

    /// Turns the volume `notches` steps of the wheel's step, unmuting it.
    pub(crate) fn step_volume(&mut self, notches: i32) {
        if notches == 0 {
            return;
        }
        let from = self.sound.settings.effective_volume();
        let volume = volume::stepped(from, notches, self.sound.settings.volume_step);
        self.sound.settings.volume = volume;
        self.sound.settings.muted = false;
        self.online.set_volume(volume);
        self.sound.settings.save();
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
fn volume_unless_typing(notches: i32) -> Effect {
    Effect::UnlessTyping(Box::new(Message::Shortcut(Shortcut::Volume(notches))))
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
    fn songs_mute_full_screen_and_focus_have_keys() {
        let shortcut = |key: Key, modifiers| match from_key(press(key, modifiers)) {
            Some(Message::Shortcut(shortcut)) => Some(shortcut),
            _ => None,
        };
        let (plain, ctrl, shift) = (Modifiers::empty(), Modifiers::CTRL, Modifiers::SHIFT);
        let right = || Key::Named(Named::ArrowRight);
        assert_eq!(shortcut(right(), ctrl), Some(Shortcut::Next));
        assert_eq!(
            shortcut(Key::Named(Named::ArrowLeft), ctrl),
            Some(Shortcut::Previous)
        );
        assert_eq!(
            shortcut(Key::Character("M".into()), plain),
            Some(Shortcut::Mute)
        );
        assert_eq!(
            shortcut(Key::Named(Named::F11), plain),
            Some(Shortcut::FullScreen)
        );
        assert_eq!(
            shortcut(Key::Character("f".into()), ctrl),
            Some(Shortcut::FocusSearch)
        );
        assert_eq!(
            shortcut(Key::Character("/".into()), shift),
            Some(Shortcut::FocusSearch)
        );
        assert_eq!(
            shortcut(Key::Named(Named::Tab), plain),
            Some(Shortcut::FocusNext)
        );
        assert_eq!(
            shortcut(Key::Named(Named::Tab), shift),
            Some(Shortcut::FocusPrevious)
        );
        assert_eq!(shortcut(right(), ctrl | shift), None);
    }

    #[test]
    fn ctrl_f_shows_the_sidebar_and_puts_the_focus_in_the_search_box() {
        let mut app = App::new();
        app.show_sidebar = false;
        let effect = app.shortcut(Shortcut::FocusSearch);
        assert!(app.show_sidebar);
        assert!(matches!(effect, Effect::Focus(Focus::Search)));
    }

    #[test]
    fn the_shortcuts_turn_the_volume_and_jump_through_the_song() {
        let mut app = App::new();
        app.sound.settings.volume = 50.0;
        app.sound.settings.volume_step = 5;
        // ↑ first asks the window whether a text field has the focus.
        assert_eq!(app.shortcut(Shortcut::VolumeUp).units(), 1);
        assert_eq!(app.sound.settings.volume, 50.0);
        let _ = app.shortcut(Shortcut::Volume(1));
        assert_eq!(app.sound.settings.volume, 55.0);
        let _ = app.shortcut(Shortcut::Volume(-2));
        assert_eq!(app.sound.settings.volume, 45.0);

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
        app.sound.settings.volume = 50.0;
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
        assert_eq!(app.sound.settings.volume, 50.0, "the volume stays");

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
}
