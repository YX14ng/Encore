//! The player's shortcuts. On the keyboard: ↑ and ↓ turn the volume by the mouse wheel's step,
//! ← and → go back or forward five seconds, Space plays or pauses, Ctrl+→ and Ctrl+← go to the
//! next or previous song, M mutes, F11 goes full screen, Ctrl+F and / go to the search box, Tab
//! and Shift+Tab move between text fields, and Alt+← and Alt+→ go back and forward through the
//! screens. Keys a text field takes (← and → or letters while typing a search) never reach
//! them, and while search suggestions show, ↑ and ↓ go through those instead. ↑ and ↓ leave the
//! volume alone while a text field has the focus.
//!
//! On the mouse: the side buttons go back and forward through the screens, as in a browser.

use crate::effect::{Effect, Focus};
use iced::keyboard::{self, Key, Modifiers, key::Named};
use iced::mouse;

use crate::{App, Message, playlists, volume};

/// How far ← and → jump.
const SEEK_SECONDS: f32 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    VolumeUp,
    VolumeDown,
    /// Five seconds back in the song.
    SeekBack,
    SeekForward,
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
    /// Back as in a browser: closes what covers the screens, else shows the screen before.
    GoBack,
    /// Forward to the screen Back left.
    GoForward,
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
    } else if modifiers == Modifiers::ALT {
        with_alt(&key)?
    } else {
        return None;
    };
    Some(Message::Shortcut(shortcut))
}

fn plain(key: &Key) -> Option<Shortcut> {
    let shortcut = match key.as_ref() {
        Key::Named(Named::ArrowUp) => Shortcut::VolumeUp,
        Key::Named(Named::ArrowDown) => Shortcut::VolumeDown,
        Key::Named(Named::ArrowLeft) => Shortcut::SeekBack,
        Key::Named(Named::ArrowRight) => Shortcut::SeekForward,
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

/// Alt+← and Alt+→, a browser's keys for its Back and Forward.
fn with_alt(key: &Key) -> Option<Shortcut> {
    match key.as_ref() {
        Key::Named(Named::ArrowLeft) => Some(Shortcut::GoBack),
        Key::Named(Named::ArrowRight) => Some(Shortcut::GoForward),
        _ => None,
    }
}

/// The shortcut of a mouse button press, if it is one: the side buttons, wherever the pointer
/// is and whatever is under it (no widget uses them).
pub fn from_mouse(
    event: iced::Event,
    _status: iced::event::Status,
    _window: iced::window::Id,
) -> Option<Message> {
    let iced::Event::Mouse(mouse::Event::ButtonPressed(button)) = event else {
        return None;
    };
    let shortcut = match button {
        mouse::Button::Back => Shortcut::GoBack,
        mouse::Button::Forward => Shortcut::GoForward,
        _ => return None,
    };
    Some(Message::Shortcut(shortcut))
}

impl App {
    pub(crate) fn shortcut(&mut self, shortcut: Shortcut) -> Effect {
        match shortcut {
            Shortcut::VolumeUp if self.online.step_suggestion(-1) => {}
            Shortcut::VolumeDown if self.online.step_suggestion(1) => {}
            Shortcut::VolumeUp => return volume_unless_typing(1),
            Shortcut::VolumeDown => return volume_unless_typing(-1),
            Shortcut::Volume(notches) => self.step_volume(notches),
            Shortcut::SeekBack => self.jump(-SEEK_SECONDS),
            Shortcut::SeekForward => self.jump(SEEK_SECONDS),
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
            Shortcut::GoBack => return self.back_like_a_browser(),
            Shortcut::GoForward => return self.forward_like_a_browser(),
        }
        Effect::none()
    }

    /// Closes what covers the screens (a song's menu, a playlist dialog, the full screen view,
    /// the now playing page), one at a time; with the screens in sight, shows the one before.
    /// The mini player has no screens to go through.
    fn back_like_a_browser(&mut self) -> Effect {
        if self.window.mini.is_some() {
            return Effect::none();
        }
        if self.song_menu.is_none() && self.dialog.is_some() {
            return self.handle(Message::Playlist(playlists::Event::Close));
        }
        match self.wants().escape {
            Some(close) => self.handle(close),
            None => self.go_back(),
        }
    }

    /// Shows the screen Back left, while the screens are in sight.
    fn forward_like_a_browser(&mut self) -> Effect {
        let covered =
            self.window.mini.is_some() || self.dialog.is_some() || self.wants().escape.is_some();
        if covered {
            return Effect::none();
        }
        self.go_forward()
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
            Some(Message::Shortcut(Shortcut::SeekBack))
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
    fn the_side_buttons_and_alt_arrows_go_through_the_screens() {
        let from_button = |button| {
            let event = iced::Event::Mouse(mouse::Event::ButtonPressed(button));
            let window = iced::window::Id::unique();
            match from_mouse(event, iced::event::Status::Captured, window) {
                Some(Message::Shortcut(shortcut)) => Some(shortcut),
                _ => None,
            }
        };
        assert_eq!(from_button(mouse::Button::Back), Some(Shortcut::GoBack));
        assert_eq!(
            from_button(mouse::Button::Forward),
            Some(Shortcut::GoForward)
        );
        assert_eq!(from_button(mouse::Button::Left), None);
        assert_eq!(from_button(mouse::Button::Middle), None);

        let from_alt = |key| match from_key(press(Key::Named(key), Modifiers::ALT)) {
            Some(Message::Shortcut(shortcut)) => Some(shortcut),
            _ => None,
        };
        assert_eq!(from_alt(Named::ArrowLeft), Some(Shortcut::GoBack));
        assert_eq!(from_alt(Named::ArrowRight), Some(Shortcut::GoForward));
        assert_eq!(from_alt(Named::ArrowUp), None);
    }

    #[test]
    fn back_and_forward_go_through_the_screens_as_in_a_browser() {
        use crate::Screen;
        use crate::library::Shelf;

        let mut app = App::new();
        app.go_to(Screen::Explore);
        app.go_to(Screen::Library(Shelf::Albums));

        let _ = app.shortcut(Shortcut::GoBack);
        assert_eq!(app.screen, Screen::Explore);
        let _ = app.shortcut(Shortcut::GoBack);
        assert_eq!(app.screen, Screen::Home);
        // Nowhere further back: it stays.
        let _ = app.shortcut(Shortcut::GoBack);
        assert_eq!(app.screen, Screen::Home);

        let _ = app.shortcut(Shortcut::GoForward);
        assert_eq!(app.screen, Screen::Explore);
        let _ = app.shortcut(Shortcut::GoForward);
        assert_eq!(app.screen, Screen::Library(Shelf::Albums));
        // Nowhere further forward either.
        let _ = app.shortcut(Shortcut::GoForward);
        assert_eq!(app.screen, Screen::Library(Shelf::Albums));
    }

    #[test]
    fn back_closes_what_covers_the_screens_before_it_leaves_one() {
        use crate::Screen;

        let mut app = App::new();
        app.go_to(Screen::Explore);
        let _ = app.handle(Message::NowPlaying(crate::now_playing::Event::Toggle));
        assert!(app.page.is_some());

        // Forward waits while the page covers the screens; Back closes the page.
        let _ = app.shortcut(Shortcut::GoBack);
        assert!(app.page.is_none());
        assert_eq!(app.screen, Screen::Explore);

        let _ = app.handle(Message::ToggleImmersive);
        assert!(app.immersive);
        let _ = app.shortcut(Shortcut::GoBack);
        assert!(!app.immersive);
        assert_eq!(app.screen, Screen::Explore);

        // With the screens in sight again, Back leaves the screen, and Forward returns to it.
        let _ = app.shortcut(Shortcut::GoBack);
        assert_eq!(app.screen, Screen::Home);
        let _ = app.handle(Message::ToggleImmersive);
        let _ = app.shortcut(Shortcut::GoForward);
        assert_eq!(
            app.screen,
            Screen::Home,
            "Forward waits under the full screen view"
        );
        let _ = app.handle(Message::ExitImmersive);
        let _ = app.shortcut(Shortcut::GoForward);
        assert_eq!(app.screen, Screen::Explore);

        // A dialog closes first, and the screen under it stays.
        let _ = app.playlist_event(playlists::Event::OpenNew);
        assert!(app.dialog.is_some());
        let _ = app.shortcut(Shortcut::GoForward);
        let _ = app.shortcut(Shortcut::GoBack);
        assert!(app.dialog.is_none());
        assert_eq!(app.screen, Screen::Explore);

        // The mini player has no screens.
        app.window.mini = Some(crate::geometry::Size::new(1280.0, 800.0));
        let _ = app.shortcut(Shortcut::GoBack);
        assert_eq!(app.screen, Screen::Explore);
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
        let _ = app.shortcut(Shortcut::SeekForward);
        assert_eq!(app.playback.elapsed, 25);
        app.playback.elapsed = 3;
        let _ = app.shortcut(Shortcut::SeekBack);
        assert_eq!(app.playback.elapsed, 0, "never before the start");
        app.playback.elapsed = 197;
        let _ = app.shortcut(Shortcut::SeekForward);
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
