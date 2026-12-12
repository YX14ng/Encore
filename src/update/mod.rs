//! How the app reacts to messages: `App::update` and the `match` over every message, which
//! hands the longer work to `playback` (songs starting and ending), `ticks` (the clock and the
//! answers about the playing song), `sound` (play, volume, the audio screen), `settings`
//! (theme, language, plugins), `display` (full screen, mini player, looks, pictures), `places`
//! (sidebar entries, the library, collections), `downloads` and `signing`.

mod display;
mod downloads;
pub(crate) mod lyric_scroll;
mod places;
mod playback;
mod settings;
mod signing;
mod sound;
mod ticks;

use crate::effect::{Effect, WindowOp};
use rust_i18n::t;

use crate::library::Account;
use crate::volume;

use crate::{App, Message, Screen, discord, mini_player};

impl App {
    /// Applies one message to the state and returns the work it starts (downloads, requests),
    /// then tells the desktop's media controls what is playing.
    pub(crate) fn update(&mut self, message: Message) -> Effect {
        // At rest no frames come, so the clock would be as old as the last one: a wheel over
        // the lyrics would start browsing in the past and end at once. Never back, so a clock
        // set ahead (tests move it past animations that way) stays.
        self.window.now = self.window.now.max(std::time::Instant::now());
        let task = self.handle(message);
        self.arrange_songs();
        self.show_loading_song();
        self.publish_media();
        // The covers of the song in the player and the next ones, wherever they came from.
        let covers = self.online.fetch_queue_covers();
        Effect::batch([task, covers])
    }

    /// Tells the desktop's media controls (MPRIS) and Discord about the song and the playback
    /// state. Discord only hears about real songs, not the samples.
    fn publish_media(&mut self) {
        let playing = self.online.playing_track().filter(|_| self.plugins.discord);
        let presence = playing.map(|track| discord::Presence {
            title: track.title.clone(),
            artist: track.artist.clone(),
            album: track.album.clone(),
            cover_url: track.cover_url.clone(),
            duration: self.playback.duration,
            elapsed: self.playback.elapsed,
            playing: self.playback.is_playing,
            session: self.together.discord_session(),
        });
        self.discord.update(presence);
        self.share_with_listeners();

        let Some(media) = &mut self.media else {
            return;
        };
        let song = &self.now_playing;
        media.publish(
            &song.title,
            &song.artist,
            &song.album,
            song.art_url.as_deref(),
            self.playback.duration,
            self.playback.elapsed,
            self.playback.is_playing,
        );
    }

    pub(crate) fn handle(&mut self, message: Message) -> Effect {
        match message {
            // Nothing to play or pause before a song is picked.
            Message::TogglePlay if !self.has_song() => {}
            Message::TogglePlay => return self.toggle_play(),
            Message::Tick(now) => {
                // A window minimized without losing the focus first is caught here, once a
                // second, as is one shown again without getting it.
                let ask = (!self.window.focused).then_some(Effect::Window(WindowOp::AskMinimized));
                return Effect::batch([self.tick(now)].into_iter().chain(ask));
            }
            Message::WindowFocused(focused) => {
                self.window.focused = focused;
                if focused {
                    self.window.minimized = false;
                } else {
                    return Effect::Window(WindowOp::AskMinimized);
                }
            }
            // Wayland never says: the window is taken as shown.
            Message::Minimized(minimized) => self.window.minimized = minimized.unwrap_or(false),
            Message::Frame(now) => return self.frame(now),
            Message::ToggleSidebar => self.show_sidebar = !self.show_sidebar,
            Message::TogglePanel(panel) => return self.toggle_panel(panel),
            Message::ToggleSection(section) => self.sidebar.toggle(section),
            Message::Select(item) => return self.select(item),
            Message::Rating(event) => return self.rating_event(event),
            Message::Video(event) => return self.video_event(event),
            Message::Renewal(event) => return self.renewal_event(event),
            Message::ToggleVideo => return self.toggle_video(),
            Message::NowPlaying(event) => return self.now_playing_event(event),
            Message::Visualizer(event) => self.visualizer.event(event),
            Message::Next => {
                if self.online.is_active() {
                    return self.play_next_online();
                }
                if self.sampling() {
                    self.next_sample();
                }
            }
            Message::WindowResized(size) => {
                self.window.width = size.width;
                self.window.height = size.height;
            }
            Message::SearchChanged(query) => return self.online.query_changed(query),
            Message::SuggestionsLoaded(request, result) => {
                self.online.suggestions_loaded(request, result);
            }
            Message::PickSuggestion(term) => {
                self.online.query = term;
                self.go_to(Screen::Search);
                return self.online.search();
            }
            Message::DismissSuggestions => self.online.dismiss_suggestions(),
            Message::Search => {
                self.go_to(Screen::Search);
                return self.online.search();
            }
            Message::SearchFinished(search, result) => {
                return self.online.search_finished(search, result);
            }
            Message::SetFilter(filter) => {
                self.go_to(Screen::Search);
                self.online.set_filter(filter);
            }
            Message::ImageFetched(url, bytes) => return self.image_fetched(url, bytes),
            Message::CoverLooked(url, looks) => {
                if self.shows_cover_of(&url) {
                    self.set_cover_looks(looks);
                }
            }
            Message::OpenTile(tile) => {
                self.go_to(Screen::Collection);
                let check = self.check_download(&tile);
                return Effect::batch([self.online.open(tile), check]);
            }
            // An answer about a collection left before it loaded.
            Message::CollectionLoaded(id, _) if !self.online.take_opening(&id) => {}
            Message::CollectionLoaded(_, opened) => return self.collection_loaded(opened),
            Message::CollectionRefreshed(Ok(fresh)) => {
                let refreshed = self.online.collection_refreshed(fresh);
                return Effect::batch([refreshed, self.fetch_covers_in_sight()]);
            }
            // The copy that is shown stays.
            Message::CollectionRefreshed(Err(_)) => {}
            Message::MoreTracks(id, Ok((tracks, more))) => {
                return self.more_tracks(&id, tracks, more);
            }
            // The songs loaded so far stay; the rest of the playlist is missing.
            Message::MoreTracks(_, Err(_)) => {}
            Message::ShelfScrolled(scroll) => {
                self.shelf_scroll = scroll;
                return self.fetch_shelf_images();
            }
            Message::CollectionScrolled(scroll) => {
                self.collection_scroll = scroll;
                return self.fetch_covers_in_sight();
            }
            Message::PlayQueue(tracks, index) => return self.online.play_queue(tracks, index),
            Message::PlayAll(tracks, shuffle) => {
                if shuffle && !self.sound.settings.shuffle {
                    self.sound.settings.shuffle = true;
                    self.sound.settings.save();
                }
                return self.online.play_all(tracks, shuffle);
            }
            Message::AddToQueue(track) => return self.online.add_to_queue(track),
            Message::QueueJump(index) => return self.online.play(index),
            Message::QueuePlayNext(index) => return self.online.queue_play_next(index),
            Message::QueueRemove(index) => return self.online.queue_remove(index),
            Message::QueueClear => return self.online.queue_clear(),
            Message::OpenTogether => self.go_to(Screen::Together),
            Message::Together(event) => return self.together_event(event),
            Message::Discord(event) => return self.discord_event(event),
            Message::ToggleMini => return self.toggle_mini(),
            Message::MiniEntered(size) => {
                self.window.mini = Some(size);
                return Effect::Window(crate::effect::WindowOp::Shrink(mini_player::SIZE.into()));
            }
            Message::PlayTop => {
                let (opens, task) = self.online.play_top();
                if opens {
                    self.go_to(Screen::Collection);
                }
                return task;
            }
            Message::AudioReady(index, id, path) => return self.start_online(index, &id, path),
            Message::Prefetched(id, path) => self.online.prefetched(id, path),
            Message::WarmedUp(id) => self.online.warmed_up(&id),
            Message::RadioLoaded(seed, songs) => {
                // A guest plays what the host plays; its own queue does not go on.
                if !self.together.is_guest() {
                    return self.online.radio_loaded(seed, songs);
                }
            }
            Message::Playlist(event) => return self.playlist_event(event),
            Message::Explore(event) => return self.explore_event(event),
            Message::ToggleAutoplay => return self.toggle_autoplay(),
            Message::Back => return self.go_back(),
            Message::Forward => return self.go_forward(),
            Message::SongMenu(event) => return self.song_menu_event(event),
            Message::RadioReady(track, Ok(songs)) => return self.online.play_radio(track, songs),
            Message::RadioReady(track, Err(error)) => {
                return self.show_toast(
                    t!("song_menu.radio_failed", title = track.title, error = error).into_owned(),
                );
            }
            Message::SongPlaceFound(Ok(tile)) => return self.handle(Message::OpenTile(tile)),
            Message::SongPlaceFound(Err(error)) => return self.show_toast(error),
            Message::GoToArtist(name) => return self.go_to_artist(name),
            Message::SongOrder(event) => {
                self.song_order.handle(event);
                self.arrange_songs();
                // Other songs come into sight: their covers.
                return match self.screen {
                    Screen::Collection => self.fetch_covers_in_sight(),
                    _ => self.fetch_shelf_images(),
                };
            }
            Message::Account(event) => return self.account_event(event),
            #[cfg(windows)]
            Message::MainWindowFound(handle) => {
                self.media =
                    crate::media_keys::MediaKeys::start(Some(handle as *mut std::ffi::c_void));
            }
            Message::Downloads(event) => return self.downloads_event(event),
            Message::LyricsLoaded(id, lyrics) => self.lyrics_loaded(&id, lyrics),
            Message::RetryLyrics => return self.retry_lyrics(),
            Message::TranslationLoaded(translation) => self.translation_loaded(translation),
            Message::MediaKey(key) => return self.media_key(key),
            Message::Escape => {
                if let Some(message) = self.wants().escape {
                    return self.update(message);
                }
            }
            Message::ToggleImmersive => return self.set_immersive(!self.immersive),
            Message::ExitImmersive => return self.set_immersive(false),
            Message::LastFm(event) => return self.lastfm.event(event),
            Message::Previous => return self.previous(),
            Message::LyricsScrolled(lines) => self.lyrics_scrolled(lines),
            Message::LyricLine(index) => self.lyric_clicked(index),
            // With no song, the bar has nothing to jump through.
            Message::Seeking(_) if !self.has_song() => {}
            Message::Seeking(seconds) => self.sound.seeking = Some(seconds),
            Message::SeekDone => {
                if let Some(seconds) = self.sound.seeking.take() {
                    self.seek(seconds);
                }
            }
            Message::VolumeChanged(volume) => self.volume_changed(volume),
            Message::VolumeDone => self.sound.settings.save(),
            Message::VolumeScrolled(delta) => {
                let notches = volume::notches(&mut self.sound.volume_scroll, delta);
                self.step_volume(notches);
            }
            Message::Shortcut(shortcut) => return self.shortcut(shortcut),
            Message::Update(event) => return self.update_event(event),
            Message::ToggleMute => self.toggle_mute(),
            Message::ToggleShuffle => return self.toggle_shuffle(),
            Message::CycleRepeat => return self.cycle_repeat(),
            Message::OpenSettings(tab) => self.open_settings(tab),
            Message::PickTheme(name) => self.pick_theme(name),
            Message::PickLanguage(language) => return self.pick_language(language),
            Message::PickAccent(accent) => self.pick_accent(accent),
            Message::SetPlugin(plugin, on) => return self.set_plugin(plugin, on),
            Message::SegmentsLoaded(id, Ok(segments)) => self.segments_loaded(id, segments),
            // Without SponsorBlock's answer the song simply plays whole.
            Message::SegmentsLoaded(_, Err(_)) | Message::NotificationShown => {}
            Message::ReloadThemes => self.reload_themes(),
            Message::AudioChanged(change) => self.audio_changed(change),
            Message::AudioChangeDone => self.apply_audio(),
            Message::AudioOutput(device) => self.audio_output(device),
        }
        Effect::none()
    }

    /// The session is lost for good: remember how long it lasted and ask to sign in again,
    /// keeping the saved library on screen meanwhile.
    pub(crate) fn session_lost(&mut self) {
        crate::notes::session("asking the user to sign in again");
        if !self.session_expired {
            self.session_expired = true;
            self.session_log.expired(crate::unix_time::seconds());
            self.session_log.save();
        }
        if !matches!(self.account, Account::SignedIn(_)) {
            // Nothing saved to show: offer the sign-in buttons.
            self.account = Account::SignedOut;
        }
    }
}
