//! The window: sidebar, center column (top bar, screen, player bar) and lyrics, and the little
//! state the prototype keeps: what is selected, which sections are open, which panels show and
//! whether the song plays.

use std::sync::Arc;

use gpui::{
    Context, FontWeight, IntoElement, ParentElement, Render, RenderImage, ScrollHandle, Styled,
    Window, div, prelude::*, px, relative,
};

use crate::data::{LyricLine, Sample, Track};
use crate::{home, lyrics_panel, player_bar, sidebar, theme, top_bar};

/// The sidebar's entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nav {
    Home,
    Explore,
    Mixes,
    History,
    Songs,
    Albums,
    Artists,
    Subscriptions,
    Podcasts,
    Downloads,
    NewPlaylist,
    Liked,
    Playlist(usize),
    Account,
}

/// The sidebar's foldable sections.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Music,
    Library,
    Playlists,
}

/// Below these widths the sidebar and the lyrics step aside, as in `src/layout.rs`.
const SIDEBAR_MIN_WIDTH: f32 = 720.0;
const LYRICS_MIN_WIDTH: f32 = 1100.0;

pub struct Encore {
    pub sample: Sample,
    pub selected: Nav,
    closed: Vec<Section>,
    pub show_sidebar: bool,
    pub show_lyrics: bool,
    pub playing: bool,
    /// Seconds into the song.
    pub elapsed: u32,
    pub hour: u32,
    pub lyrics: Vec<LyricLine>,
    pub lyrics_scroll: ScrollHandle,
    /// The blurred cover behind the greeting.
    pub backdrop: Option<Arc<RenderImage>>,
}

impl Encore {
    pub fn new(sample: Sample, hour: u32, backdrop: Option<Arc<RenderImage>>) -> Self {
        let lyrics = sample.lyrics(&sample.tracks[0]);
        Self {
            sample,
            selected: Nav::Home,
            closed: Vec::new(),
            show_sidebar: true,
            show_lyrics: true,
            playing: false,
            elapsed: 93,
            hour,
            lyrics,
            lyrics_scroll: ScrollHandle::new(),
            backdrop,
        }
    }

    pub fn track(&self) -> &Track {
        &self.sample.tracks[0]
    }

    pub fn is_open(&self, section: Section) -> bool {
        !self.closed.contains(&section)
    }

    pub fn toggle(&mut self, section: Section) {
        match self.closed.iter().position(|closed| *closed == section) {
            Some(index) => {
                self.closed.remove(index);
            }
            None => self.closed.push(section),
        }
    }

    /// The last line that started by now.
    pub fn current_line(&self) -> Option<usize> {
        let now = self.elapsed * 1000;
        self.lyrics.iter().rposition(|line| line.start_ms <= now)
    }
}

impl Render for Encore {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = f32::from(window.viewport_size().width);
        let sidebar = self.show_sidebar && width >= SIDEBAR_MIN_WIDTH;
        let lyrics = self.show_lyrics && width >= LYRICS_MIN_WIDTH;
        let center_width = width
            - if sidebar { theme::SIDEBAR_WIDTH } else { 0.0 }
            - if lyrics { theme::LYRICS_WIDTH } else { 0.0 };

        let screen = match self.selected {
            Nav::Home => home::view(self, center_width),
            other => placeholder(other),
        };
        let center = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(theme::center())
            .child(top_bar::view(self, cx))
            .child(div().flex().flex_col().flex_1().min_h_0().child(screen))
            .child(player_bar::view(self, cx));

        div()
            .flex()
            .size_full()
            .font_family(theme::FONT)
            .line_height(relative(theme::LINE_HEIGHT))
            .text_color(theme::text())
            .when(sidebar, |root| root.child(sidebar::view(self, cx)))
            .child(center)
            .when(lyrics, |root| {
                root.child(lyrics_panel::view(self, window, cx))
            })
    }
}

/// Every screen but Home is out of the prototype.
fn placeholder(item: Nav) -> gpui::AnyElement {
    div()
        .flex_1()
        .p(px(32.0))
        .child(
            div()
                .text_size(px(26.0))
                .font_weight(FontWeight::BOLD)
                .child(format!("{item:?}")),
        )
        .child(
            div()
                .pt(px(12.0))
                .text_color(theme::text_secondary())
                .child("This screen is not in the GPUI prototype."),
        )
        .into_any_element()
}
