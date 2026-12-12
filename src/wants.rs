//! What the app needs from the front-end's clock and keys while it runs: how often to look
//! at the song, the one-second tick, what Escape does, and the listen-together link. The
//! front-end turns it into timers and listeners (iced: `App::subscription`).

use std::time::Duration;

use crate::layout::{self, Panel};
use crate::{App, Message, together};

/// The timers, keys and connections the app needs now.
#[derive(Debug, Clone)]
pub struct Wants {
    /// `Message::Frame` this often, or not at all.
    pub frames: Option<FrameRate>,
    /// `Message::Tick` every second.
    pub tick: bool,
    /// What Escape sends, if it does anything.
    pub escape: Option<Message>,
    pub together: Option<together::Link>,
}

/// How often `Message::Frame` comes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameRate {
    /// With every frame the screen draws, while something slides: a fixed timer would land a
    /// step on one screen frame and two on the next.
    Display,
    /// About 30 a second: the lyrics, the video and crossfades stay on time.
    Song,
    /// A few a second: soon enough to notice mpv went on into the next song.
    Quarter,
}

impl FrameRate {
    /// The timer's interval, or `None` for the screen's own frames.
    pub fn interval(self) -> Option<Duration> {
        match self {
            Self::Display => None,
            Self::Song => Some(Duration::from_millis(33)),
            Self::Quarter => Some(Duration::from_millis(250)),
        }
    }
}

impl App {
    pub(crate) fn wants(&self) -> Wants {
        let sliding = self.words.scroll.is_moving(self.window.now)
            || self.page_sliding()
            || self.words.browse.is_some();
        let rate = if sliding {
            FrameRate::Display
        } else if self.follows_the_song() {
            FrameRate::Song
        } else {
            FrameRate::Quarter
        };
        let frames = (self.playback.is_playing
            || sliding
            || (self.immersive && self.visualizer.is_showing() && !self.window.minimized))
            .then_some(rate);
        // Escape closes a song's menu, else a playlist dialog, else the search suggestions,
        // else leaves the immersive view, else closes the now playing page.
        let escape = if self.song_menu.is_some() {
            Some(Message::SongMenu(crate::song_menu::Event::Close))
        } else if self.dialog.is_some() {
            Some(Message::Playlist(crate::playlists::Event::Close))
        } else if self.online.has_suggestions() {
            Some(Message::DismissSuggestions)
        } else if self.immersive {
            Some(Message::ExitImmersive)
        } else if self.page.is_some() {
            Some(Message::NowPlaying(crate::now_playing::Event::Close))
        } else {
            None
        };
        Wants {
            frames,
            tick: self.playback.is_playing,
            escape,
            together: self.together.link(),
        }
    }

    /// Whether something moves with the song between its seconds: synced lyrics or the video
    /// on screen, the immersive view (its slow zoom, the visualizer), or a crossfade.
    fn follows_the_song(&self) -> bool {
        // A crossfade is sound: it goes on in a minimized window.
        if self.online.is_fading() {
            return true;
        }
        // Nothing on screen moves in a minimized window.
        if self.window.minimized {
            return false;
        }
        if self.immersive {
            return true;
        }
        if self.window.mini.is_some() {
            return false;
        }
        let lyrics_shown = match self.page {
            Some(page) => page.tab == crate::now_playing::Tab::Lyrics,
            None => {
                let columns = layout::visible_columns(
                    self.window.width,
                    self.show_sidebar,
                    self.panel.is_some(),
                );
                self.panel == Some(Panel::Lyrics) && columns.panel
            }
        };
        self.video.on || (lyrics_shown && !self.words.lyrics.synced().is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn at_rest_nothing_runs() {
        let app = App::new();
        assert!(!app.playback.is_playing);
        let wants = app.wants();
        assert_eq!(wants.frames, None);
        assert!(!wants.tick);
        assert!(wants.escape.is_none());
        assert!(wants.together.is_none());
    }

    #[test]
    fn playing_ticks_and_looks_at_the_song() {
        let mut app = App::new();
        app.playback.is_playing = true;
        let wants = app.wants();
        assert!(wants.tick);
        assert!(wants.frames.is_some());
    }

    #[test]
    fn suggestions_go_away_with_escape_or_on_leaving_and_the_heading_keeps_the_search() {
        use crate::Screen;

        let mut app = App::new();
        let suggest = |app: &mut App| {
            let _ = app.online.query_changed("ad".to_string());
            let request = app.online.suggestion_request();
            app.online
                .suggestions_loaded(request, Ok(vec!["ado".to_string()]));
            assert!(app.online.has_suggestions());
        };

        suggest(&mut app);
        let _ = app.update(Message::Escape);
        assert!(!app.online.has_suggestions());

        suggest(&mut app);
        app.go_to(Screen::Explore);
        assert!(
            !app.online.has_suggestions(),
            "left with the box still open"
        );

        app.online.query = "ado".to_string();
        let _ = app.update(Message::Search);
        app.online.query = "adele, still being typed".to_string();
        assert_eq!(app.online.results().query, "ado");
    }

    #[test]
    fn escape_closes_a_playlist_dialog_before_leaving_the_full_screen_view() {
        let mut app = App::new();
        app.immersive = true;
        let focus = app.playlist_event(crate::playlists::Event::OpenNew);
        assert!(matches!(
            focus,
            crate::effect::Effect::Focus(crate::effect::Focus::PlaylistName)
        ));
        let _ = app.update(Message::Escape);
        assert!(app.dialog.is_none());
        assert!(app.immersive, "one press, one thing closed");
    }

    #[test]
    fn immersive_escape_leaves_it() {
        let mut app = App::new();
        app.immersive = true;
        assert!(matches!(app.wants().escape, Some(Message::ExitImmersive)));
    }

    #[test]
    fn a_minimized_window_only_looks_at_the_song_a_few_times_a_second() {
        let mut app = App::new();
        app.playback.is_playing = true;
        app.immersive = true;
        assert_eq!(app.wants().frames, Some(FrameRate::Song));

        let _ = app.update(Message::WindowFocused(false));
        let _ = app.update(Message::Minimized(Some(true)));
        assert_eq!(app.wants().frames, Some(FrameRate::Quarter));

        let _ = app.update(Message::WindowFocused(true));
        assert_eq!(app.wants().frames, Some(FrameRate::Song));

        // Wayland does not say: the window counts as shown.
        let _ = app.update(Message::Minimized(None));
        assert_eq!(app.wants().frames, Some(FrameRate::Song));
    }

    #[test]
    fn sliding_lyrics_want_every_frame() {
        let mut app = App::new();
        let now = app.window.now;
        app.words.scroll.go_to(5.0, now);
        assert_eq!(app.wants().frames, Some(FrameRate::Display));
    }
}
