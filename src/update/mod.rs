//! How the app reacts to messages: `App::update` and the `match` over every message. The
//! helpers it calls are in `playback` (songs starting and ending), `display` (full screen, mini
//! player, looks) and `places` (sidebar entries and the library).

mod display;
mod downloads;
pub(crate) mod lyric_scroll;
mod places;
mod playback;
mod signing;

use crate::effect::Effect;
use rust_i18n::t;

use crate::library::Account;
use crate::media_keys::MediaKey;
use crate::online::Poll;
use crate::queue::Repeat;
use crate::volume;

use crate::{App, Message, Screen, audio_settings, discord, i18n, mini_player, session, themes};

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
            Message::TogglePlay => {
                // A song that never started (or nothing loaded) starts again instead.
                if let Some(restart) = self.online.restart_if_stuck(self.window.now) {
                    return restart;
                }
                self.playback.toggle();
                if self.online.is_active() {
                    self.online.set_paused(!self.playback.is_playing);
                }
            }
            Message::Tick(now) => {
                self.window.now = now;
                let mut scrobble = Effect::none();
                if self.playback.is_playing
                    && self.sound.settings.repeat != Repeat::One
                    && let Some((track, prefetch)) = self.online.crossfade(
                        self.sound.settings.crossfade,
                        self.sound.settings.speed,
                        self.sound.settings.repeat == Repeat::All,
                    )
                {
                    let started = self.song_started(track);
                    return Effect::batch([prefetch, started]);
                }
                if let Some(started) = self.went_on() {
                    return started;
                }
                if self.online.is_active() {
                    match self.online.poll() {
                        Poll::Position(seconds) => {
                            self.playback.elapsed = seconds;
                            if self.sound.format.is_none() {
                                self.sound.format = self.online.format_label();
                            }
                            if self.playback.duration == 0 {
                                self.playback.duration = self.online.duration().unwrap_or(0);
                            }
                            if self.plugins.lastfm {
                                scrobble = self.lastfm.progress(seconds);
                            }
                            self.skip_offtopic();
                        }
                        Poll::Finished => return self.song_finished(),
                        Poll::NotOpened => return self.song_not_opened(),
                        Poll::Waiting => {}
                    }
                } else if self.demo.on {
                    self.playback.tick();
                }
                self.follow_lyrics();
                return Effect::batch([scrobble, self.follow_host()]);
            }
            Message::Frame(now) => {
                self.window.now = now;
                self.step_lyrics_browse();
                // Keep the lyrics on the beat between the one-second ticks.
                if self.online.is_active() && self.playback.is_playing {
                    if let Some(started) = self.went_on() {
                        return started;
                    }
                    self.online.step_fade();
                    self.follow_lyrics();
                    self.video_step();
                }
                if self.immersive && self.plugins.visualizer {
                    let playing = self.playback.is_playing && self.online.is_active();
                    let position = self.online.position_ms().filter(|_| playing);
                    self.visualizer
                        .step(position.map(|millis| f64::from(millis) / 1000.0));
                }
            }
            Message::ToggleSidebar => self.show_sidebar = !self.show_sidebar,
            Message::TogglePanel(panel) => {
                self.panel = (self.panel != Some(panel)).then_some(panel);
            }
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
                if self.demo.on {
                    self.next_track();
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
            Message::ImageFetched(url, bytes) => {
                let keep = match &bytes {
                    Ok(bytes) if self.offline.wants_image(&url) => {
                        crate::offline::save_image(url.clone(), bytes.clone())
                    }
                    _ => Effect::none(),
                };
                let looks = if self.online.image_fetched(url.clone(), bytes) {
                    self.show_cover(&url)
                } else {
                    Effect::none()
                };
                return Effect::batch([keep, looks]);
            }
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
            Message::CollectionLoaded(_, Ok(opened)) => {
                let shown = self.online.collection_loaded(Ok(opened.collection));
                let more = opened
                    .more
                    .map_or_else(Effect::none, |more| self.online.load_more(more));
                return Effect::batch([shown, more]);
            }
            Message::CollectionRefreshed(Ok(fresh)) => {
                let refreshed = self.online.collection_refreshed(fresh);
                return Effect::batch([refreshed, self.fetch_covers_in_sight()]);
            }
            // The copy that is shown stays.
            Message::CollectionRefreshed(Err(_)) => {}
            Message::CollectionLoaded(_, Err(error)) => {
                return self.online.collection_loaded(Err(error));
            }
            Message::MoreTracks(id, Ok((tracks, more))) => {
                // Pages of a playlist that was left are dropped, and stop coming.
                if self.online.more_tracks_loaded(&id, tracks)
                    && let Some(more) = more
                {
                    let next = self.online.load_more(more);
                    return Effect::batch([next, self.fetch_covers_in_sight()]);
                }
                return self.fetch_covers_in_sight();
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
            Message::ToggleAutoplay => {
                self.sound.settings.autoplay = !self.sound.settings.autoplay;
                self.sound.settings.save();
                return self.online.set_autoplay(self.sound.settings.autoplay);
            }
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
            Message::LyricsLoaded(id, lyrics) => {
                if self
                    .online
                    .playing_track()
                    .is_some_and(|track| track.id == id)
                {
                    self.words.lyrics = lyrics;
                    self.romanize_lyrics();
                    self.translate_lyrics();
                    self.follow_lyrics();
                }
            }
            Message::TranslationLoaded(translation) => self.translation_loaded(translation),
            Message::MediaKey(key) => {
                let playing = self.playback.is_playing;
                return match key {
                    MediaKey::Toggle => self.handle(Message::TogglePlay),
                    MediaKey::Play if !playing => self.handle(Message::TogglePlay),
                    MediaKey::Pause if playing => self.handle(Message::TogglePlay),
                    MediaKey::Next => self.handle(Message::Next),
                    MediaKey::Previous => self.handle(Message::Previous),
                    MediaKey::Play | MediaKey::Pause => Effect::none(),
                };
            }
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
            Message::VolumeChanged(volume) => {
                self.sound.settings.volume = volume;
                self.sound.settings.muted = false;
                self.online.set_volume(volume);
            }
            Message::VolumeDone => self.sound.settings.save(),
            Message::VolumeScrolled(delta) => {
                let notches = volume::notches(&mut self.sound.volume_scroll, delta);
                self.step_volume(notches);
            }
            Message::Shortcut(shortcut) => return self.shortcut(shortcut),
            Message::Update(event) => return self.update_event(event),
            Message::ToggleMute => {
                self.sound.settings.muted = !self.sound.settings.muted;
                self.online
                    .set_volume(self.sound.settings.effective_volume());
                self.sound.settings.save();
            }
            Message::ToggleShuffle => {
                self.sound.settings.shuffle = !self.sound.settings.shuffle;
                self.sound.settings.save();
                return self.online.set_shuffle(self.sound.settings.shuffle);
            }
            Message::CycleRepeat => {
                self.sound.settings.repeat = self.sound.settings.repeat.next();
                self.sound.settings.save();
                return self.online.set_repeat(self.sound.settings.repeat);
            }
            Message::OpenSettings(tab) => {
                if tab == crate::settings_view::Tab::Audio {
                    // Headphones may have been plugged in since the screen was last open.
                    self.sound.devices = self.online.audio_devices();
                }
                self.go_to(Screen::Settings(tab));
            }
            Message::PickTheme(name) => {
                self.looks.appearance.theme = name;
                self.looks.appearance.save();
                self.apply_appearance();
            }
            Message::PickLanguage(language) => {
                i18n::apply(language.as_deref());
                self.looks.appearance.language = language;
                self.looks.appearance.save();
                self.romanize_lyrics();
                return self.retranslate();
            }
            Message::PickAccent(accent) => {
                self.looks.appearance.accent = accent;
                self.looks.appearance.save();
                self.apply_appearance();
            }
            Message::SetPlugin(plugin, on) => {
                self.plugins.set(plugin, on);
                self.plugins.save();
                self.romanize_lyrics();
                return self.retranslate();
            }
            Message::SegmentsLoaded(id, Ok(segments)) => {
                // A late answer about the song before must not replace this song's parts.
                if self
                    .online
                    .playing_track()
                    .is_some_and(|track| track.id == id)
                {
                    self.skip_segments = Some((id, segments));
                    self.skip_offtopic();
                }
            }
            // Without SponsorBlock's answer the song simply plays whole.
            Message::SegmentsLoaded(_, Err(_)) | Message::NotificationShown => {}
            Message::ReloadThemes => {
                (self.looks.themes, self.looks.theme_errors) = themes::load_all();
                self.apply_appearance();
            }
            Message::AudioChanged(change) => {
                if self.sound.settings.change(change) {
                    self.apply_audio();
                } else if let audio_settings::AudioChange::Speed(_) = change {
                    // Speed is cheap to change, so it follows the slider while dragging; it is
                    // saved once the slider is let go.
                    self.sound.error = self.online.apply_audio(&self.sound.settings).err();
                }
            }
            Message::AudioChangeDone => self.apply_audio(),
            Message::AudioOutput(device) => {
                self.sound.settings.output = device;
                self.sound.devices = self.online.audio_devices();
                self.apply_audio();
            }
        }
        Effect::none()
    }

    /// Applies the audio screen's settings to mpv and saves them.
    fn apply_audio(&mut self) {
        self.sound.error = self.online.apply_audio(&self.sound.settings).err();
        self.sound.settings.save();
    }

    /// The session is lost for good: remember how long it lasted and ask to sign in again,
    /// keeping the saved library on screen meanwhile.
    pub(crate) fn session_lost(&mut self) {
        crate::notes::session("asking the user to sign in again");
        if !self.session_expired {
            self.session_expired = true;
            self.session_log.expired(session::now());
            self.session_log.save();
        }
        if !matches!(self.account, Account::SignedIn(_)) {
            // Nothing saved to show: offer the sign-in buttons.
            self.account = Account::SignedOut;
        }
    }
}
