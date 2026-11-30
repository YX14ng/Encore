//! The window and the looks: the full screen (immersive) view, the mini player, the cover's
//! colors and the theme.

use iced::{Task, window};

use crate::{App, Message, cover_looks, offline, theme};

impl App {
    /// Enters or leaves the immersive view, switching the window to full screen and back.
    pub(crate) fn set_immersive(&mut self, immersive: bool) -> Task<Message> {
        if self.immersive == immersive {
            return Task::none();
        }
        self.immersive = immersive;
        if !immersive && self.page.is_none() {
            self.stop_video();
        }
        let mode = if immersive {
            window::Mode::Fullscreen
        } else {
            window::Mode::Windowed
        };
        let full_screen = window::latest().and_then(move |id| window::set_mode(id, mode));
        Task::batch([full_screen, self.visualize_playing()])
    }

    /// Starts measuring the playing song for the visualizer, which only the immersive view
    /// shows, unless it is measured already.
    pub(crate) fn visualize_playing(&mut self) -> Task<Message> {
        if !self.immersive || !self.plugins.visualizer {
            return Task::none();
        }
        let (Some(track), Some(path)) = (self.online.playing_track(), self.online.playing_file())
        else {
            return Task::none();
        };
        if self
            .visualizer
            .song
            .as_ref()
            .is_some_and(|(id, _)| *id == track.id)
        {
            return Task::none();
        }
        self.visualizer
            .analyze(track.id.clone(), path.to_path_buf())
    }

    /// Shrinks the window into the mini player (above other windows), or gives it back its size.
    pub(super) fn toggle_mini(&mut self) -> Task<Message> {
        if let Some((id, size)) = self.window.mini.take() {
            return Task::batch([
                window::set_level(id, window::Level::Normal),
                window::resize(id, size),
            ]);
        }
        let leave_immersive = self.set_immersive(false);
        let shrink = window::latest()
            .and_then(|id| window::size(id).map(move |size| Message::MiniEntered(id, size)));
        Task::batch([leave_immersive, shrink])
    }

    /// Once a download is asked for, saves its covers so they show without a connection.
    /// Covers that are not in memory yet are downloaded again and saved when they arrive.
    pub(crate) fn save_offline_covers(&mut self, task: Task<Message>) -> Task<Message> {
        let Some(collection) = self.offline.take_new() else {
            return task;
        };
        let (cached, missing): (Vec<String>, Vec<String>) = offline::image_urls(&collection)
            .map(str::to_string)
            .partition(|url| self.online.has_image(url));
        Task::batch([
            task,
            offline::save_cached_images(cached),
            self.online.refetch_images(missing),
        ])
    }

    /// Puts a freshly downloaded cover on the player and behind the home greeting. The large
    /// cover only goes on the player: the background and the accent come from the small one.
    pub(crate) fn show_cover(&mut self, url: &str) -> Task<Message> {
        let Some(usual) = self
            .online
            .playing_track()
            .and_then(|track| track.cover_url.clone())
        else {
            return Task::none();
        };
        self.now_playing.cover = self.online.playing_cover(&usual);
        if self.online.is_large_cover(url) {
            return Task::none();
        }
        self.look_at_cover(url)
    }

    /// Works out the background and accent color of cover `url` away from the window's
    /// thread (decoding and blurring a large cover takes longer than a frame); until then the
    /// looks stay as they are. With the cover not downloaded yet, they go plain.
    pub(crate) fn look_at_cover(&mut self, url: &str) -> Task<Message> {
        if !self.online.has_image(url) {
            self.set_cover_looks((None, None));
            return Task::none();
        }
        let url = url.to_string();
        let path = url.clone();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    cover_looks(crate::download::cached_image(&path).as_deref())
                })
                .await
                .unwrap_or((None, None))
            },
            move |looks| Message::CoverLooked(url.clone(), looks),
        )
    }

    /// Whether `url` is the cover of the song playing, whose looks the window takes.
    pub(crate) fn shows_cover_of(&self, url: &str) -> bool {
        self.online
            .playing_track()
            .is_some_and(|track| track.cover_url.as_deref() == Some(url))
    }

    /// Puts a cover's blurred background behind the home greeting and its color on the accent.
    pub(super) fn set_cover_looks(&mut self, (backdrop, color): crate::CoverLooks) {
        self.looks.backdrop = backdrop;
        self.looks.cover_color = color;
        self.apply_appearance();
    }

    /// Draws with the chosen theme and accent from the next frame on.
    pub(crate) fn apply_appearance(&mut self) {
        theme::set_palette(
            self.looks
                .appearance
                .palette(&self.looks.themes, self.looks.cover_color),
        );
    }
}
