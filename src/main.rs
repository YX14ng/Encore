//! Encore: a YouTube Music desktop player written with iced.
// No console window behind Encore on Windows; debug builds keep it for their logs.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

// The interface's texts in every language, from `locales/`; English fills any gap.
rust_i18n::i18n!("locales", fallback = "en");

mod account;
mod artist;
mod artist_links;
mod audio;
mod audio_settings;
mod audio_view;
mod backdrop;
mod browse;
mod clock;
mod collection;
mod context_area;
mod discord;
mod discord_ipc;
mod discord_pipe;
mod download;
mod explore;
mod home;
mod http;
mod i18n;
mod immersive;
mod lastfm;
mod layout;
mod library;
mod lyrics;
mod lyrics_focus;
mod lyrics_source;
mod lyrics_translation;
mod media_keys;
mod mini_player;
mod mixer;
mod mock;
mod navigation;
mod notes;
mod notifications;
mod now_playing;
mod offline;
mod online;
mod platform;
mod playback_log;
mod player;
mod playlists;
mod plugins;
mod profile;
mod queue;
mod queue_view;
mod rating;
mod renewal;
mod romanize;
mod scrobbler;
mod search;
mod session;
mod settings_view;
mod shortcuts;
mod sidebar;
mod sign_in_window;
mod silence;
mod song;
mod song_menu;
mod song_order;
mod sponsorblock;
mod store;
mod theme;
mod themes;
mod together;
mod top_bar;
mod update;
mod updater;
mod video;
mod view;
mod virtual_list;
mod visualizer;
mod volume;
mod youtube;

use std::fs;

use iced::animation::Animation;
use iced::time::Instant;
use iced::widget::image;
use iced::{Task, Theme};

use account::Browser;
use clock::Playback;
use library::{Account, LibraryData, Shelf};
use lyrics::Lyrics;
use mock::{Card, Playlist, Track};
use offline::Offline;
use online::Online;
use search::Filter;
use sidebar::{NavItem, Section, SidebarState};
use song::Song;
use youtube::{Collection, SearchPage, SearchTrack, Tile};

fn main() -> iced::Result {
    if std::env::args().nth(1).as_deref() == Some(sign_in_window::FLAG) {
        std::process::exit(sign_in_window::run());
    }
    iced::application(App::boot, App::update, App::view)
        .title("Encore")
        .subscription(App::subscription)
        .theme(App::theme)
        .font(include_bytes!("../assets/fonts/Inter-Regular.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/Inter-SemiBold.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/Inter-Bold.ttf").as_slice())
        .default_font(theme::INTER)
        .window(main_window())
        .run()
}

/// The id desktops know Encore by: its `.desktop` file, its icon and, on Wayland, its windows.
pub const APP_ID: &str = "io.github.yx14ng.Encore";

/// The main window: its size, its icon and the id that ties it to Encore's desktop entry.
fn main_window() -> iced::window::Settings {
    iced::window::Settings {
        size: iced::Size::new(1280.0, 800.0),
        icon: iced::window::icon::from_file_data(
            include_bytes!("../assets/app/hicolor/256x256/io.github.yx14ng.Encore.png"),
            None,
        )
        .ok(),
        platform_specific: platform_window(),
        ..Default::default()
    }
}

/// On Linux, the id that ties the window to Encore's desktop entry.
#[cfg(target_os = "linux")]
fn platform_window() -> iced::window::settings::PlatformSpecific {
    iced::window::settings::PlatformSpecific {
        application_id: APP_ID.to_string(),
        ..Default::default()
    }
}

#[cfg(not(target_os = "linux"))]
fn platform_window() -> iced::window::settings::PlatformSpecific {
    iced::window::settings::PlatformSpecific::default()
}

/// Asks for the main window's handle, which the Windows media controls need.
#[cfg(windows)]
fn main_window_found() -> Task<Message> {
    iced::window::oldest()
        .and_then(iced::window::raw_id::<Message>)
        .map(Message::MainWindowFound)
}

#[cfg(not(windows))]
fn main_window_found() -> Task<Message> {
    Task::none()
}

/// Everything the app remembers between frames.
struct App {
    tracks: Vec<Track>,
    sidebar: SidebarState,
    playback: Playback,
    show_sidebar: bool,
    /// The right panel, if it is open.
    panel: Option<layout::Panel>,
    /// The playing file's format for the player bar, like "OPUS 152".
    audio_format: Option<String>,
    /// In the mini player: the window and the size it had before.
    mini: Option<(iced::window::Id, iced::Size)>,
    /// The listen-together session, if any.
    together: together::Together,
    playlists: Vec<Playlist>,
    recents: Vec<Card>,
    mixes: Vec<Card>,
    backdrop: Option<image::Handle>,
    /// How the user rated the playing song on YouTube Music.
    rating: rating::Rating,
    /// The songs disliked in Encore, skipped when they come up again.
    disliked: rating::Disliked,
    /// The music video of the playing song, in the immersive view.
    video: video::Video,
    /// The now playing page, when it is open.
    page: Option<now_playing::Page>,
    /// The bars that move with the music in the immersive view.
    visualizer: visualizer::Visualizer,
    current: usize,
    /// The sample songs play when nothing from YouTube does (only in tests).
    samples: bool,
    lyrics: Lyrics,
    window_width: f32,
    window_height: f32,
    /// When the app started; the background zoom is measured from here.
    started: Instant,
    /// The time of the latest tick or animation frame.
    now: Instant,
    /// The lyric line the panel is scrolled to, animated when it changes.
    lyrics_scroll: Animation<f32>,
    /// Where the user scrolled the lyrics by hand (a line index) and when; `None` follows the
    /// song.
    lyrics_browse: Option<update::lyric_scroll::Browse>,
    /// The song shown in the player bar while it downloads, so the bar changes at once.
    loading_shown: Option<String>,
    /// How long YouTube Music sessions last, measured.
    session_log: session::SessionLog,
    /// YouTube stopped accepting the saved session; a banner asks to sign in again.
    session_expired: bool,
    /// The lyrics in the Latin alphabet, a line per line of `lyrics`, when they are in Japanese,
    /// Korean or Chinese and the plugin is on.
    romanized: Option<Vec<String>>,
    /// The song playing's lyrics translated by YouTube Music, as it sent them.
    translation: Option<lyrics_translation::Translation>,
    /// That translation, a line per line of `lyrics`, when it matches them and the plugin is on.
    translated: Option<Vec<String>>,
    /// How far the open collection's song list is scrolled, so only the rows in sight are built.
    collection_scroll: virtual_list::Scroll,
    /// How far the library screen's list is scrolled.
    shelf_scroll: virtual_list::Scroll,
    /// The part of a touchpad scroll over the volume bar not yet a whole step.
    volume_scroll: f32,
    /// Renewing the session while Encore is open.
    renewal: renewal::Renewal,
    /// What the center column shows.
    screen: Screen,
    /// Search, downloads and audio.
    online: Online,
    /// The track shown in the player bar.
    now_playing: Song,
    /// Signed in or not, and the library once signed in.
    account: Account,
    /// The cookies.txt path typed on the account screen.
    cookie_path: String,
    /// Downloaded collections and the download in progress.
    offline: Offline,
    /// Whether the immersive (full screen) view is showing.
    immersive: bool,
    /// Encore's entry in the desktop's media controls, if there is a session bus.
    media: Option<media_keys::MediaKeys>,
    /// The "Listening to …" status on Discord.
    discord: discord::Discord,
    /// Scrobbling to Last.fm.
    lastfm: scrobbler::LastFm,
    /// Volume, shuffle and repeat, remembered between sessions.
    audio_settings: audio_settings::AudioSettings,
    /// Whether the downloads are being moved to another folder, and what went wrong last time.
    download_folder: offline::FolderStatus,
    /// Where the progress bar is being dragged to, in seconds.
    seeking: Option<f32>,
    /// What mpv said when it refused the audio filters, shown on the audio screen.
    audio_error: Option<String>,
    /// The sound outputs offered on the audio screen, asked of mpv when it opens.
    audio_devices: Vec<audio::Device>,
    /// The chosen theme and accent.
    appearance: themes::Appearance,
    /// The built-in and custom themes.
    themes: Vec<themes::Theme>,
    /// Custom theme files that could not be read.
    theme_errors: Vec<String>,
    /// The most colorful color of the playing song's cover, for the "from cover" accent.
    cover_color: Option<iced::Color>,
    /// Which optional features are on.
    plugins: plugins::Plugins,
    /// The playing video's SponsorBlock segments, by video id.
    skip_segments: Option<(String, Vec<sponsorblock::Segment>)>,
    /// The playlist dialog over the window, if one is open.
    dialog: Option<playlists::Dialog>,
    /// The note at the bottom of the window and its number, to know when it goes.
    toast: Option<(u64, String)>,
    /// The screens Back goes to, the latest last, with the collection each one showed.
    history: Vec<navigation::Place>,
    /// The screens Back left, for Forward.
    forward: Vec<navigation::Place>,
    /// The search and order of the long song list on screen.
    song_order: song_order::SongOrder,
    /// The menu of a right-clicked song, while it is open.
    song_menu: Option<song_menu::Menu>,
    /// Looking for and installing new versions.
    updater: updater::Updater,
    /// Songs that could not be played one after another; a few in a row stop skipping ahead.
    failed_in_a_row: u32,
    explore: explore::Explore,
}

/// The screens of the center column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    Home,
    Search,
    Collection,
    Library(Shelf),
    Account,
    Settings(settings_view::Tab),
    Together,
    Explore,
    /// A mood's or genre's page, opened from Explore.
    Genre,
}

/// Everything that can happen in the app.
#[derive(Debug, Clone)]
enum Message {
    TogglePlay,
    Tick(Instant),
    Frame(Instant),
    ToggleSidebar,
    /// Opens the right panel with this content, or closes it if it already shows it.
    TogglePanel(layout::Panel),
    ToggleSection(Section),
    Select(NavItem),
    Rating(rating::Event),
    Video(video::Event),
    ToggleVideo,
    NowPlaying(now_playing::Event),
    Visualizer(visualizer::Event),
    Next,
    WindowResized(iced::Size),
    SearchChanged(String),
    SuggestionsLoaded(u64, Result<Vec<String>, String>),
    PickSuggestion(String),
    Search,
    /// Search number `.0` answered.
    SearchFinished(u64, Result<SearchPage, String>),
    SetFilter(Filter),
    ImageFetched(String, Result<Vec<u8>, String>),
    /// The background and accent color worked out from cover `url`.
    CoverLooked(String, CoverLooks),
    OpenTile(Tile),
    /// The collection with id `.0` loaded.
    CollectionLoaded(String, Result<youtube::Opened, String>),
    /// A fresh copy of a collection that was shown as it was left.
    CollectionRefreshed(Result<Collection, String>),
    /// The next page of the long playlist with this id, and what is left after it.
    MoreTracks(
        String,
        Result<(Vec<youtube::SearchTrack>, Option<youtube::MoreTracks>), String>,
    ),
    /// The open collection's song list scrolled.
    CollectionScrolled(virtual_list::Scroll),
    /// The library screen's list scrolled.
    ShelfScrolled(virtual_list::Scroll),
    PlayQueue(Vec<SearchTrack>, usize),
    /// An album's or playlist's Play (or, with `true`, Shuffle) button.
    PlayAll(Vec<SearchTrack>, bool),
    AddToQueue(SearchTrack),
    QueueJump(usize),
    QueuePlayNext(usize),
    QueueRemove(usize),
    QueueClear,
    OpenTogether,
    Together(together::Event),
    Discord(discord_ipc::Event),
    ToggleMini,
    /// The window to shrink into the mini player, and its size to go back to.
    MiniEntered(iced::window::Id, iced::Size),
    PlayTop,
    AudioReady(usize, Result<silence::SongFile, String>),
    Prefetched(String, Result<silence::SongFile, String>),
    /// A song after the next one finished downloading ahead.
    WarmedUp(String),
    /// Similar songs for autoplay, for the song with this id.
    RadioLoaded(String, Result<Vec<youtube::SearchTrack>, String>),
    ToggleAutoplay,
    Playlist(playlists::Event),
    Explore(explore::Event),
    Back,
    /// Forward, to the screen Back left.
    Forward,
    /// The search box and order of the long song list on screen.
    SongOrder(song_order::Event),
    /// The menu a right click on a song opens.
    SongMenu(song_menu::Event),
    /// A keyboard shortcut of the player.
    Shortcut(shortcuts::Shortcut),
    /// Looking for and installing a new version of Encore.
    Update(updater::Event),
    /// Songs like `0` (from its menu's "Start radio"), or why YouTube did not give them.
    RadioReady(SearchTrack, Result<Vec<SearchTrack>, String>),
    /// The artist or album a song's menu asked for, or why it was not found.
    SongPlaceFound(Result<Tile, String>),
    /// An artist's name under the song playing was clicked.
    GoToArtist(String),
    OpenAccount,
    SignInWindow,
    /// The sign-in window closed: the session's cookies, or why there are none.
    SignInWindowClosed(Result<String, String>),
    /// Signing in again with no window finished: the new session, or why not.
    /// A sign-in with no window, started by renewal run `.0`, ended.
    SilentSignIn(u64, Result<String, sign_in_window::Silent>),
    /// The main window's handle, for the Windows media controls.
    #[cfg(windows)]
    MainWindowFound(u64),
    SignInWith(Browser),
    CookiePathChanged(String),
    ImportCookies,
    SignedIn(Result<LibraryData, String>),
    Restored(Result<LibraryData, library::RestoreError>),
    SignOut,
    SignedOut,
    Renewal(renewal::Event),
    DownloadCollection(Collection),
    /// The whole song list of a collection to download (every page of a playlist), or why it
    /// could not be fetched; the collection as shown goes with it.
    DownloadListReady(Collection, Result<Collection, String>),
    OfflineTrackDone(Result<std::path::PathBuf, String>),
    /// Settings → Audio: choose where downloads are kept.
    PickDownloadFolder,
    /// The folder picked, or `None` if the dialog was closed.
    DownloadFolderPicked(Option<std::path::PathBuf>),
    /// Back to Encore's own downloads folder.
    UseDefaultDownloadFolder,
    /// The downloads were moved to the folder (`None` is the default one), or why not.
    DownloadFolderMoved(Option<std::path::PathBuf>, Result<(), String>),
    RemoveDownload(String),
    /// The whole song list of downloaded playlist `id` as YouTube Music has it now, to see
    /// whether it changed.
    DownloadChecked(String, Result<Collection, String>),
    /// Update pressed on a downloaded playlist that changed.
    UpdateDownload(String),
    OpenOffline(String),
    LyricsLoaded(String, Lyrics),
    TranslationLoaded(lyrics_translation::Translation),
    ToggleImmersive,
    ExitImmersive,
    MediaKey(media_keys::MediaKey),
    LastFmConnect,
    LastFmConnected(Result<lastfm::Session, String>),
    LastFmDisconnect,
    LastFmAnswered(Result<(), lastfm::ApiError>),
    Scrobbled(Result<(), lastfm::ApiError>),
    Previous,
    /// The lyrics were scrolled by hand, this many lines down (up when negative).
    LyricsScrolled(f32),
    /// A line of the synced lyrics was clicked.
    LyricLine(usize),
    Seeking(f32),
    SeekDone,
    VolumeChanged(f32),
    VolumeDone,
    /// The mouse wheel turned over the volume bar.
    VolumeScrolled(iced::mouse::ScrollDelta),
    ToggleMute,
    ToggleShuffle,
    CycleRepeat,
    OpenSettings(settings_view::Tab),
    PickTheme(String),
    PickAccent(themes::Accent),
    /// A language picked on the appearance screen; `None` follows the system.
    PickLanguage(Option<String>),
    ReloadThemes,
    SetPlugin(plugins::Plugin, bool),
    SegmentsLoaded(String, Result<Vec<sponsorblock::Segment>, String>),
    NotificationShown,
    AudioChanged(audio_settings::AudioChange),
    AudioChangeDone,
    /// A sound output picked on the audio screen (mpv's name), or `None` for the default.
    AudioOutput(Option<String>),
}

impl App {
    /// iced's own widgets (scrollbars, text inputs, switches) follow the palette's lightness.
    fn theme(&self) -> Theme {
        if theme::palette().light {
            Theme::Light
        } else {
            Theme::Dark
        }
    }

    /// The initial state, plus restoring a saved session in the background.
    fn boot() -> (Self, Task<Message>) {
        let mut app = Self::new();
        app.apply_appearance();
        app.online.seed_images(app.offline.saved_images());
        // Show the library saved by the last session at once; it reloads in the background.
        let cached_images = match library::load_cache() {
            Some(cached) => {
                let images = app.online.fetch_images(cached.home_image_urls());
                app.account = Account::SignedIn(Box::new(cached));
                images
            }
            None => Task::none(),
        };
        let restore = match app.online.client() {
            Some(client) => {
                if !matches!(app.account, Account::SignedIn(_)) {
                    app.account = Account::Checking;
                }
                Task::perform(library::restore(client), Message::Restored)
            }
            None => Task::none(),
        };
        // Downloads left unfinished when Encore closed go on.
        let downloads = app.offline.resume();
        let update = app.check_for_update_at_start();
        // Listens kept from a run without network go now, not after the next song.
        let scrobbles = app.lastfm.flush();
        (
            app,
            Task::batch([
                cached_images,
                restore,
                downloads,
                update,
                scrobbles,
                main_window_found(),
            ]),
        )
    }

    fn new() -> Self {
        // Tests start on a sample song, so their screens have something to show.
        Self::starting(cfg!(test))
    }

    /// The app at start: with nothing playing, or (`samples`) on the first sample song, which
    /// plays on its own clock.
    fn starting(samples: bool) -> Self {
        // The language comes first: the YouTube client below asks in it.
        let appearance = themes::Appearance::load();
        i18n::apply(appearance.language.as_deref());
        let tracks = mock::parse_tracks(include_str!("../assets/mock/tracks.tsv"));
        let first = tracks.first().expect("tracks.tsv lists at least one track");
        let (themes, theme_errors) = themes::load_all();
        let (duration, elapsed, (backdrop, cover_color), lyrics, now_playing) = if samples {
            (
                first.duration,
                93,
                load_cover(first),
                load_lyrics(first),
                Song::from_mock(first),
            )
        } else {
            (0, 0, (None, None), Lyrics::Idle, Song::nothing())
        };
        let first_line = lyrics::current_line(lyrics.synced(), elapsed * 1000).unwrap_or(0);
        let now = Instant::now();
        let audio_settings = audio_settings::AudioSettings::load();
        // Downloads live where the user chose, read before the downloads themselves are.
        if !cfg!(test) {
            download::set_offline_folder(audio_settings.download_folder.clone());
        }

        Self {
            tracks,
            playlists: mock::parse_playlists(include_str!("../assets/mock/playlists.tsv")),
            recents: mock::parse_cards(include_str!("../assets/mock/recents.tsv")),
            mixes: mock::parse_cards(include_str!("../assets/mock/mixes.tsv")),
            backdrop,
            sidebar: SidebarState::new(),
            playback: Playback {
                elapsed,
                duration,
                is_playing: false,
            },
            show_sidebar: true,
            together: together::Together::load(),
            audio_format: None,
            mini: None,
            panel: Some(layout::Panel::Lyrics),
            rating: rating::Rating::None,
            disliked: rating::Disliked::load(),
            video: video::Video::default(),
            page: None,
            visualizer: visualizer::Visualizer::default(),
            current: 0,
            samples,
            lyrics,
            window_width: 1280.0,
            window_height: 800.0,
            started: now,
            now,
            lyrics_scroll: lyrics::scroll_animation(first_line as f32),
            lyrics_browse: None,
            loading_shown: None,
            session_log: session::SessionLog::load(),
            session_expired: false,
            romanized: None,
            translation: None,
            translated: None,
            volume_scroll: 0.0,
            collection_scroll: virtual_list::Scroll::default(),
            shelf_scroll: virtual_list::Scroll::default(),
            renewal: renewal::Renewal::default(),
            screen: Screen::Home,
            online: Online::new(&audio_settings),
            now_playing,
            account: Account::SignedOut,
            cookie_path: String::new(),
            offline: Offline::load(),
            immersive: false,
            // Windows ties the media controls to the window, which does not exist yet.
            // Tests stay off the desktop's media controls.
            media: if cfg!(test) {
                None
            } else {
                media_keys::MediaKeys::start(None)
            },
            discord: discord::Discord::start(),
            lastfm: scrobbler::LastFm::load(),
            audio_settings,
            download_folder: offline::FolderStatus::default(),
            seeking: None,
            audio_error: None,
            audio_devices: Vec::new(),
            appearance,
            themes,
            theme_errors,
            cover_color,
            plugins: plugins::Plugins::load(),
            skip_segments: None,
            dialog: None,
            toast: None,
            history: Vec::new(),
            forward: Vec::new(),
            song_order: song_order::SongOrder::default(),
            song_menu: None,
            updater: updater::Updater::new(),
            failed_in_a_row: 0,
            explore: explore::Explore::default(),
        }
    }
}

/// Reads the sample track's cover from disk: blurred for the home background, and its most
/// colorful color for the accent.
fn load_cover(track: &Track) -> (Option<image::Handle>, Option<iced::Color>) {
    cover_looks(fs::read(mock::cover_path(&track.cover)).ok().as_deref())
}

/// What a cover gives the interface: the blurred background and the accent color.
/// The blurred background and the accent color of a cover.
type CoverLooks = (Option<image::Handle>, Option<iced::Color>);

fn cover_looks(bytes: Option<&[u8]>) -> CoverLooks {
    match bytes {
        Some(bytes) => (
            backdrop::blurred_backdrop(bytes),
            themes::cover_color(bytes),
        ),
        None => (None, None),
    }
}

/// Reads and parses the track's lyrics. A track without lyrics, or with a file that cannot be
/// read, gets no lines.
fn load_lyrics(track: &Track) -> Lyrics {
    let Some(file) = &track.lyrics else {
        return Lyrics::Missing;
    };
    fs::read_to_string(mock::lyrics_path(file))
        .map(|text| Lyrics::Synced(lyrics::parse_lrc(&text)))
        .unwrap_or(Lyrics::Missing)
}
