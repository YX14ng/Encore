//! What the app draws and listens to: `App::view` and `App::subscription`.

use std::time::Duration;

use iced::widget::{column, container, row, stack};
use iced::{Element, Fill, Subscription, time, window};

use crate::layout::Panel;
use crate::library::Account;
use crate::sidebar::SidebarAccount;
use crate::{
    App, Message, Screen, audio_view, backdrop, collection, discord, explore, home, immersive,
    layout, library, lyrics, media_keys, mini_player, player, playlists, profile, queue_view,
    search, settings_view, sidebar, theme, together, top_bar,
};

/// How tall the visualizer's bars get in the immersive view.
const VISUALIZER_HEIGHT: f32 = 90.0;

impl App {
    /// Who is signed in, if the library knows.
    pub(crate) fn profile(&self) -> Option<&profile::Profile> {
        match &self.account {
            Account::SignedIn(data) => data.profile.as_ref(),
            _ => None,
        }
    }

    /// The profile photo, once downloaded.
    pub(crate) fn profile_photo(&self) -> Option<crate::picture::Picture> {
        let url = self.profile()?.photo_url.as_deref()?;
        self.online.image(url)
    }

    /// The state of the player bar's buttons and sliders.
    fn player_controls(&self) -> player::Controls {
        let settings = &self.sound.settings;
        player::Controls {
            rating: self.rating,
            can_rate: self.can_rate(),
            video: self.video.on,
            can_video: self.online.is_active(),
            seeking: self.sound.seeking,
            volume: settings.volume,
            muted: settings.muted,
            shuffle: settings.shuffle,
            repeat: settings.repeat,
            compact: self.player_width() < player::COMPACT_WIDTH,
            loading: self.loading_shown.is_some(),
            has_song: self.has_song(),
        }
    }

    /// How wide the player bar is: the center column, or the whole window in full screen.
    fn player_width(&self) -> f32 {
        if self.immersive || self.page.is_some() {
            return self.window.width;
        }
        let columns =
            layout::visible_columns(self.window.width, self.show_sidebar, self.panel.is_some());
        layout::center_width(self.window.width, columns)
    }

    /// Whether something moves with the song between its seconds: synced lyrics or the video
    /// on screen, the immersive view (its slow zoom, the visualizer), or a crossfade.
    fn follows_the_song(&self) -> bool {
        if self.online.is_fading() || self.immersive {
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

    /// The whole window: sidebar, center column and lyrics, or the immersive view.
    pub(crate) fn view(&self) -> Element<'_, Message> {
        use chrono::Timelike;

        if self.window.mini.is_some() {
            return mini_player::view(
                &self.now_playing,
                &self.playback,
                self.player_controls(),
                self.looks.backdrop.as_ref(),
            );
        }

        if self.immersive {
            let seconds = self
                .window
                .now
                .duration_since(self.window.started)
                .as_secs_f32();
            return immersive::view(
                &self.now_playing,
                self.looks.backdrop.as_ref(),
                backdrop::zoom_at(seconds),
                self.lyrics_view(lyrics::IMMERSIVE),
                self.video.on.then(|| self.video.view()),
                (self.plugins.visualizer && self.visualizer.is_showing())
                    .then(|| self.visualizer.view(VISUALIZER_HEIGHT)),
                player::view(
                    &self.now_playing,
                    &self.playback,
                    self.player_controls(),
                    self.sound.format.as_deref(),
                ),
            );
        }

        let hour = chrono::Local::now().hour();
        let columns =
            layout::visible_columns(self.window.width, self.show_sidebar, self.panel.is_some());
        let seconds = self
            .window
            .now
            .duration_since(self.window.started)
            .as_secs_f32();
        let content = match self.screen {
            Screen::Home => {
                let sections = match &self.account {
                    Account::SignedIn(data) => home::Sections::Personal {
                        history: &data.history,
                        mixes: &data.mixes,
                        playlists: &data.playlists,
                        albums: &data.albums,
                        shared: self.online.shared_view(),
                    },
                    _ if self.demo.on => home::Sections::Sample {
                        recents: &self.recents,
                        mixes: &self.mixes,
                    },
                    account => home::Sections::SignedOut {
                        checking: matches!(
                            account,
                            Account::Checking | Account::SigningIn | Account::Waiting
                        ),
                    },
                };
                home::view(
                    hour,
                    layout::center_width(self.window.width, columns),
                    self.looks.backdrop.as_ref(),
                    backdrop::zoom_at(seconds),
                    sections,
                )
            }
            Screen::Search => search::view(self.online.results()),
            Screen::Collection => {
                let (collection, status, shared) = self.online.collection();
                let own = collection.is_some_and(|collection| self.is_own_playlist(&collection.id));
                collection::view(
                    collection,
                    status,
                    shared,
                    &self.offline,
                    own,
                    self.collection_scroll,
                    &self.song_order,
                )
            }
            Screen::Library(shelf) => library::shelf_view(
                shelf,
                &self.account,
                self.offline.collections(),
                self.online.shared_view(),
                self.shelf_scroll,
                &self.song_order,
            ),
            Screen::Settings(tab) => settings_view::view(
                tab,
                match tab {
                    settings_view::Tab::Appearance => settings_view::appearance(
                        &self.looks.appearance,
                        self.looks.appearance.language.as_deref(),
                        &self.looks.themes,
                        &self.looks.theme_errors,
                        self.looks.cover_color.map(Into::into),
                    ),
                    settings_view::Tab::Audio => audio_view::view(
                        &self.sound.settings,
                        &self.sound.devices,
                        self.sound.error.as_deref(),
                        &self.download_folder,
                    ),
                    settings_view::Tab::Plugins => self.plugins.view(),
                    settings_view::Tab::About => crate::updater::about(&self.updater),
                },
            ),
            Screen::Together => together::view(&self.together),
            Screen::Explore => explore::view(&self.explore, self.online.shared_view()),
            Screen::Genre => explore::genre_view(&self.explore, self.online.shared_view()),
            Screen::Account => column![
                library::account_view(
                    &self.account,
                    self.session_notes(),
                    &self.cookie_path,
                    self.profile_photo(),
                ),
                self.lastfm.view()
            ]
            .into(),
        };

        let center = container(column![
            top_bar::view(
                columns.sidebar,
                self.panel.filter(|_| columns.panel),
                self.screen != Screen::Home,
                self.can_go_forward(),
                self.together.is_active(),
            ),
            self.session_banner(),
            crate::updater::banner(&self.updater),
            content,
            player::view(
                &self.now_playing,
                &self.playback,
                self.player_controls(),
                self.sound.format.as_deref(),
            )
        ])
        .width(Fill)
        .height(Fill)
        .style(|_| theme::panel(theme::center_bg()));

        let main: Element<'_, Message> = if let Some(page) = self.page {
            // The page takes the window above the player bar.
            column![
                self.page_view(page),
                player::view(
                    &self.now_playing,
                    &self.playback,
                    self.player_controls(),
                    self.sound.format.as_deref(),
                )
            ]
            .into()
        } else {
            row![]
                .push(columns.sidebar.then(|| {
                    sidebar::view(
                        &self.sidebar,
                        // The sample playlists only stand in for the user's in tests.
                        if self.demo.on { &self.playlists } else { &[] },
                        &self.online.query,
                        self.online.suggestions(),
                        self.online.highlighted_suggestion(),
                        SidebarAccount {
                            signed_in: matches!(self.account, Account::SignedIn(_)),
                            profile: self.profile(),
                            photo: self.profile_photo(),
                            playlists: match &self.account {
                                Account::SignedIn(data) => Some(&data.playlists),
                                _ => None,
                            },
                            covers: self.online.shared_view().covers,
                            highlight: matches!(
                                self.screen,
                                Screen::Home
                                    | Screen::Library(_)
                                    | Screen::Account
                                    | Screen::Explore
                            ),
                        },
                    )
                }))
                .push(center)
                .push(
                    self.panel
                        .filter(|_| columns.panel)
                        .map(|panel| match panel {
                            Panel::Lyrics => self.lyrics_view(lyrics::PANEL),
                            Panel::Queue => queue_view::view(
                                self.online.queue(),
                                self.online.autoplay(),
                                self.online.shared_view(),
                            ),
                        }),
                )
                .into()
        };

        stack![main]
            .push(
                self.toast
                    .as_ref()
                    .map(|(_, message)| playlists::toast(message)),
            )
            .push(self.dialog.as_ref().map(|dialog| {
                playlists::dialog(dialog, self.own_playlists(), self.online.shared_view())
            }))
            .push(self.song_menu.as_ref().map(|menu| {
                crate::song_menu::view(menu, iced::Size::new(self.window.width, self.window.height))
            }))
            .into()
    }

    /// The banner over the center column once the session expired, with a button to sign in
    /// again.
    fn session_banner(&self) -> Option<Element<'_, Message>> {
        use iced::widget::{button, row, text};
        if !self.session_expired {
            return None;
        }
        let again = button(text(rust_i18n::t!("session.sign_in_again")).size(13))
            .on_press(Message::Account(crate::account::Event::OpenWindow))
            .padding([6, 14])
            .style(|_, status| {
                let mut style = theme::flat_button(status, false);
                style.background = Some(theme::accent().into());
                style.text_color = theme::text_primary();
                style.border = iced::border::rounded(16);
                style
            });
        let banner = row![
            text(rust_i18n::t!("session.expired_banner"))
                .size(13)
                .width(Fill),
            again
        ]
        .spacing(16)
        .align_y(iced::Center)
        .padding([10, 24]);
        Some(
            container(banner)
                .width(Fill)
                .style(|_| container::background(theme::tint(0.08)))
                .into(),
        )
    }

    /// How long the session has worked and how long the last one lasted, for the account
    /// screen.
    fn session_notes(&self) -> Vec<String> {
        [
            self.session_log.age_text(crate::session::now()),
            self.session_log.last_text(),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// The lyrics in `style`, scrolled to the current line.
    pub(crate) fn lyrics_view(&self, style: lyrics::Style) -> Element<'_, Message> {
        let current = lyrics::current_line(self.words.lyrics.synced(), self.position_ms());
        let scroll = self.browsed_line().unwrap_or_else(|| {
            self.words
                .scroll
                .interpolate_with(|line| line, self.window.now)
        });
        lyrics::view(
            &self.words.lyrics,
            self.words.romanized.as_deref(),
            self.words.translated.as_deref(),
            current,
            scroll,
            style,
        )
    }

    /// The clock while playing, animation frames while something moves, window resizes and,
    /// in the immersive view, the Escape key.
    pub(crate) fn subscription(&self) -> Subscription<Message> {
        let resize = window::resize_events().map(|(_id, size)| Message::WindowResized(size.into()));
        // Escape closes a song's menu, else leaves the immersive view, else closes the now
        // playing page.
        let escape = if self.song_menu.is_some() {
            iced::keyboard::listen().filter_map(|event| match event {
                iced::keyboard::Event::KeyPressed {
                    key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                    ..
                } => Some(Message::SongMenu(crate::song_menu::Event::Close)),
                _ => None,
            })
        } else if self.immersive {
            iced::keyboard::listen().filter_map(|event| match event {
                iced::keyboard::Event::KeyPressed {
                    key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                    ..
                } => Some(Message::ExitImmersive),
                _ => None,
            })
        } else if self.page.is_some() {
            iced::keyboard::listen().filter_map(|event| match event {
                iced::keyboard::Event::KeyPressed {
                    key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                    ..
                } => Some(Message::NowPlaying(crate::now_playing::Event::Close)),
                _ => None,
            })
        } else {
            Subscription::none()
        };
        let resize = Subscription::batch([
            resize,
            escape,
            iced::keyboard::listen().filter_map(crate::shortcuts::from_key),
            Subscription::run(media_keys::events),
            Subscription::run(discord::events),
            self.together.subscription().map(Message::Together),
        ]);

        // While something slides (the lyrics, the now playing page) a frame for each one the
        // screen draws, so the motion is even; a fixed timer would land a step on one screen
        // frame and two steps on the next. Otherwise about 30 a second keep the lyrics, the
        // video and crossfades on time, and nothing at all when nothing moves.
        let sliding = self.words.scroll.is_animating(self.window.now)
            || self.page_sliding()
            || self.words.browse.is_some();
        // With nothing that follows the song on screen, a few a second still notice soon that
        // mpv went on into the next song.
        let frames = if sliding {
            window::frames().map(Message::Frame)
        } else if self.follows_the_song() {
            time::every(Duration::from_millis(33)).map(Message::Frame)
        } else {
            time::every(Duration::from_millis(250)).map(Message::Frame)
        };

        if self.playback.is_playing {
            let tick = time::every(Duration::from_secs(1)).map(Message::Tick);
            Subscription::batch([tick, frames, resize])
        } else if sliding || (self.immersive && self.visualizer.is_showing()) {
            Subscription::batch([frames, resize])
        } else {
            resize
        }
    }
}
