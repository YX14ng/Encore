//! Which side panels fit in the window.

/// What the panel at the right shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Lyrics,
    Queue,
}

/// The narrowest the center column gets: what the compact player bar needs for all of its
/// buttons. It is also the narrowest the window gets.
pub const CENTER_MIN_WIDTH: f32 = 600.0;
/// The lowest the window gets: the top bar, the compact player bar and some of the screen.
pub const MIN_HEIGHT: f32 = 520.0;
/// Below this window width the sidebar is hidden, so the center column keeps its room.
pub const SIDEBAR_MIN_WIDTH: f32 = crate::sidebar::WIDTH + CENTER_MIN_WIDTH;
/// Below this window width the right panel (lyrics or queue) is hidden.
pub const LYRICS_MIN_WIDTH: f32 = SIDEBAR_MIN_WIDTH + crate::lyrics::WIDTH;

/// The smallest the window can be made, but for the mini player.
pub const MIN_SIZE: iced::Size = iced::Size::new(CENTER_MIN_WIDTH, MIN_HEIGHT);

/// The side panels that end up on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Columns {
    pub sidebar: bool,
    /// The right panel, with the lyrics or the queue.
    pub panel: bool,
}

/// The width left for the center column once the side panels on screen take theirs.
pub fn center_width(window: f32, columns: Columns) -> f32 {
    let sidebar = if columns.sidebar {
        crate::sidebar::WIDTH
    } else {
        0.0
    };
    let panel = if columns.panel {
        crate::lyrics::WIDTH
    } else {
        0.0
    };
    (window - sidebar - panel).max(0.0)
}

impl crate::App {
    /// The side columns on screen now.
    pub(crate) fn columns(&self) -> Columns {
        visible_columns(self.window.width, self.show_sidebar, self.panel.is_some())
    }

    /// How wide the center column is now.
    pub(crate) fn center_width(&self) -> f32 {
        center_width(self.window.width, self.columns())
    }
}

/// A panel is shown only if the user wants it and the window is wide enough for it.
pub fn visible_columns(width: f32, show_sidebar: bool, show_panel: bool) -> Columns {
    Columns {
        sidebar: show_sidebar && width >= SIDEBAR_MIN_WIDTH,
        panel: show_panel && width >= LYRICS_MIN_WIDTH,
    }
}

/// The window: its size, the clock its animations run on, and the mini player.
pub struct WindowState {
    pub width: f32,
    pub height: f32,
    /// When the app started; the background zoom is measured from here.
    pub started: std::time::Instant,
    /// The time of the latest tick or animation frame.
    pub now: std::time::Instant,
    /// In the mini player: the window and the size it had before.
    pub mini: Option<crate::geometry::Size>,
    /// Whether the window has the keyboard's focus.
    pub focused: bool,
    /// Whether the window is minimized, as far as the desktop says (Wayland does not).
    pub minimized: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn columns(sidebar: bool, panel: bool) -> Columns {
        Columns { sidebar, panel }
    }

    #[test]
    fn a_wide_window_shows_both_panels() {
        assert_eq!(visible_columns(1280.0, true, true), columns(true, true));
    }

    #[test]
    fn a_medium_window_hides_the_right_panel() {
        assert_eq!(
            visible_columns(LYRICS_MIN_WIDTH - 1.0, true, true),
            columns(true, false)
        );
    }

    #[test]
    fn a_narrow_window_hides_both_panels() {
        assert_eq!(
            visible_columns(SIDEBAR_MIN_WIDTH - 1.0, true, true),
            columns(false, false)
        );
    }

    #[test]
    fn the_center_column_never_gets_narrower_than_the_player_bar_needs() {
        for width in (CENTER_MIN_WIDTH as u32)..2000 {
            let width = width as f32;
            for (sidebar, panel) in [(true, true), (true, false), (false, true), (false, false)] {
                let columns = visible_columns(width, sidebar, panel);
                assert!(
                    center_width(width, columns) >= CENTER_MIN_WIDTH,
                    "{width} wide, sidebar {sidebar}, panel {panel}"
                );
            }
        }
    }

    #[test]
    fn the_user_toggles_still_apply() {
        assert_eq!(visible_columns(1280.0, false, true), columns(false, true));
        assert_eq!(visible_columns(1099.0, true, false), columns(true, false));
    }

    #[test]
    fn the_center_gets_what_the_panels_leave() {
        let both = visible_columns(1300.0, true, true);
        assert_eq!(center_width(1300.0, both), 1300.0 - 236.0 - 300.0);
        let none = visible_columns(1300.0, false, false);
        assert_eq!(center_width(1300.0, none), 1300.0);
    }
}
