//! The sample songs, playlists and cards the tests show, read from the files in `assets/mock/`.
//! Only in tests: the published app plays what comes from YouTube alone.
use std::path::PathBuf;

use crate::App;
use crate::color::Rgba as Color;
use crate::lyrics::{self, LyricLine, Lyrics};
use crate::song::Song;

/// A track that can be played.
pub struct Track {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: u32,
    pub cover: String,
    pub lyrics: Option<String>,
}

/// Reads `tracks.tsv`: one track per line, six tab-separated fields.
/// Lines that are empty or malformed are skipped.
pub fn parse_tracks(text: &str) -> Vec<Track> {
    text.lines().filter_map(parse_track).collect()
}

fn parse_track(line: &str) -> Option<Track> {
    let mut fields = line.split('\t');
    let title = fields.next()?;
    let artist = fields.next()?;
    let album = fields.next()?;
    let duration = fields.next()?.parse::<u32>().ok()?;
    let cover = fields.next()?;
    let lyrics = fields.next()?;
    if fields.next().is_some() {
        return None;
    }

    Some(Track {
        title: title.to_string(),
        artist: artist.to_string(),
        album: album.to_string(),
        duration,
        cover: cover.to_string(),
        lyrics: (lyrics != "-").then(|| lyrics.to_string()),
    })
}

/// A playlist in the sidebar, drawn with a colored square.
pub struct Playlist {
    pub name: String,
    pub color: Color,
}

/// Reads `playlists.tsv`: a name and a `#rrggbb` color per line.
pub fn parse_playlists(text: &str) -> Vec<Playlist> {
    text.lines().filter_map(parse_playlist).collect()
}

fn parse_playlist(line: &str) -> Option<Playlist> {
    let (name, color) = line.split_once('\t')?;
    Some(Playlist {
        name: name.to_string(),
        color: color.parse::<Color>().ok()?,
    })
}

/// A tile on the home screen: a recently played item or a mix.
pub struct Card {
    pub title: String,
    pub subtitle: String,
    pub cover: String,
}

/// Reads `recents.tsv` or `mixes.tsv`: title, subtitle and cover file per line.
pub fn parse_cards(text: &str) -> Vec<Card> {
    text.lines().filter_map(parse_card).collect()
}

fn parse_card(line: &str) -> Option<Card> {
    let mut fields = line.split('\t');
    let title = fields.next()?;
    let subtitle = fields.next()?;
    let cover = fields.next()?;
    if fields.next().is_some() {
        return None;
    }

    Some(Card {
        title: title.to_string(),
        subtitle: subtitle.to_string(),
        cover: cover.to_string(),
    })
}

/// Where a sample lyrics file lives on disk.
pub fn lyrics_path(file: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/mock")
        .join(file)
}

/// Where a cover image lives on disk, no matter where the app is started from.
pub fn cover_path(file: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/covers")
        .join(file)
}

/// The sample songs, which play when nothing from YouTube does, and the sample playlists and
/// cards.
pub struct Demo {
    pub tracks: Vec<Track>,
    /// The sample song showing.
    pub current: usize,
    /// Whether the samples play.
    pub on: bool,
    pub playlists: Vec<Playlist>,
    pub recents: Vec<Card>,
    pub mixes: Vec<Card>,
}

impl Demo {
    /// No samples.
    pub fn off() -> Self {
        Self {
            tracks: Vec::new(),
            current: 0,
            on: false,
            playlists: Vec::new(),
            recents: Vec::new(),
            mixes: Vec::new(),
        }
    }

    /// The samples of `assets/mock/`, playing.
    fn samples() -> Self {
        Self {
            tracks: parse_tracks(include_str!("../assets/mock/tracks.tsv")),
            current: 0,
            on: true,
            playlists: parse_playlists(include_str!("../assets/mock/playlists.tsv")),
            recents: parse_cards(include_str!("../assets/mock/recents.tsv")),
            mixes: parse_cards(include_str!("../assets/mock/mixes.tsv")),
        }
    }
}

/// How far into the first sample song the tests start, in seconds.
const START_AT: u32 = 93;

impl App {
    /// The app the tests start from: on the first sample song, 1:33 in, so their screens have
    /// something to show.
    pub(crate) fn new() -> Self {
        let mut app = Self::starting();
        app.demo = Demo::samples();
        let first = app.demo.tracks.first().expect("tracks.tsv lists a track");
        app.playback.duration = first.duration;
        app.playback.elapsed = START_AT;
        (app.looks.backdrop, app.looks.cover_color) = load_cover(first);
        app.words.lyrics = load_lyrics(first);
        app.now_playing = Song::from_mock(first);
        let line = lyrics::current_line(app.words.lyrics.synced(), START_AT * 1000).unwrap_or(0);
        app.words.scroll = lyrics::scroll_animation(line as f32);
        app
    }

    pub(crate) fn sampling(&self) -> bool {
        self.demo.on
    }

    /// Moves to the next sample track: new cover, new background and the clock back at zero.
    pub(crate) fn next_sample(&mut self) {
        self.show_sample((self.demo.current + 1) % self.demo.tracks.len());
    }

    pub(crate) fn previous_sample(&mut self) {
        let count = self.demo.tracks.len();
        self.show_sample((self.demo.current + count - 1) % count);
    }

    /// Shows sample track `index` from the start.
    fn show_sample(&mut self, index: usize) {
        self.demo.current = index;
        let track = &self.demo.tracks[self.demo.current];
        self.playback.elapsed = 0;
        self.playback.duration = track.duration;
        let looks = load_cover(track);
        self.words.lyrics = load_lyrics(track);
        self.now_playing = Song::from_mock(track);
        self.set_cover_looks(looks);
        self.romanize_lyrics();
        self.follow_lyrics();
    }
}

/// Reads the sample track's cover from disk: blurred for the home background, and its most
/// colorful color for the accent.
fn load_cover(track: &Track) -> crate::CoverLooks {
    crate::cover_looks(std::fs::read(cover_path(&track.cover)).ok().as_deref())
}

/// Reads and parses the track's lyrics. A track without lyrics, or with a file that cannot be
/// read, gets no lines.
fn load_lyrics(track: &Track) -> Lyrics {
    let Some(file) = &track.lyrics else {
        return Lyrics::Missing;
    };
    std::fs::read_to_string(lyrics_path(file))
        .map(|text| Lyrics::Synced(parse_lrc(&text)))
        .unwrap_or(Lyrics::Missing)
}

/// Reads an LRC file (`[mm:ss.cc] text` per line) into lines sorted by start time.
/// Metadata like `[ar:Artist]`, empty lines and lines with a broken time are skipped.
pub fn parse_lrc(text: &str) -> Vec<LyricLine> {
    let mut lines: Vec<LyricLine> = text.lines().filter_map(parse_lrc_line).collect();
    lines.sort_by_key(|line| line.start_ms);
    lines
}

fn parse_lrc_line(line: &str) -> Option<LyricLine> {
    let rest = line.strip_prefix('[')?;
    let (stamp, words) = rest.split_once(']')?;
    let (minutes, seconds) = stamp.split_once(':')?;
    let minutes = minutes.parse::<u32>().ok()?;
    let (whole, fraction) = seconds.split_once('.').unwrap_or((seconds, "0"));
    let whole = whole.parse::<u32>().ok()?;
    let millis = fraction_to_millis(fraction)?;
    let words = words.trim();
    if words.is_empty() {
        return None;
    }

    Some(LyricLine {
        start_ms: (minutes * 60 + whole) * 1000 + millis,
        text: words.to_string(),
    })
}

/// "64" (hundredths) → 640 ms, "5" (tenths) → 500 ms, "123" → 123 ms.
fn fraction_to_millis(fraction: &str) -> Option<u32> {
    if fraction.is_empty() || !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let digits: String = fraction.chars().chain("000".chars()).take(3).collect();
    digits.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_full_line() {
        let tracks =
            parse_tracks("Luz de neón\tLos Satélites\tCiudad dormida\t214\tluz.png\tluz.lrc");
        assert_eq!(tracks.len(), 1);
        let track = &tracks[0];
        assert_eq!(track.title, "Luz de neón");
        assert_eq!(track.artist, "Los Satélites");
        assert_eq!(track.album, "Ciudad dormida");
        assert_eq!(track.duration, 214);
        assert_eq!(track.cover, "luz.png");
        assert_eq!(track.lyrics.as_deref(), Some("luz.lrc"));
    }

    #[test]
    fn a_dash_means_no_lyrics() {
        let tracks = parse_tracks("Route 40\tLos Satélites\tCiudad dormida\t198\troute.png\t-");
        assert_eq!(tracks[0].lyrics, None);
    }

    #[test]
    fn skips_lines_with_missing_fields() {
        assert!(parse_tracks("Route 40\tLos Satélites\tCiudad dormida\t198\troute.png").is_empty());
    }

    #[test]
    fn skips_lines_with_extra_fields() {
        assert!(parse_tracks("a\tb\tc\t1\td\t-\textra").is_empty());
    }

    #[test]
    fn skips_lines_with_a_bad_duration() {
        assert!(
            parse_tracks("Route 40\tLos Satélites\tCiudad dormida\tabc\troute.png\t-").is_empty()
        );
    }

    #[test]
    fn ignores_empty_lines() {
        let text = "a\tb\tc\t1\td\t-\n\n\na\tb\tc\t2\td\t-\n";
        assert_eq!(parse_tracks(text).len(), 2);
    }

    #[test]
    fn reads_the_sample_file() {
        let tracks = parse_tracks(include_str!("../assets/mock/tracks.tsv"));
        assert_eq!(tracks.len(), 5);
        assert_eq!(tracks[0].title, "Luz de neón");
    }

    #[test]
    fn parses_a_playlist_with_its_color() {
        let playlists = parse_playlists("Study\t#ff5f6d");
        assert_eq!(playlists.len(), 1);
        assert_eq!(playlists[0].name, "Study");
        assert_eq!(playlists[0].color, Color::from_rgb8(0xff, 0x5f, 0x6d));
    }

    #[test]
    fn skips_playlists_with_a_bad_color() {
        assert!(parse_playlists("Study\tred-ish").is_empty());
        assert!(parse_playlists("Study").is_empty());
    }

    #[test]
    fn reads_the_sample_playlists() {
        assert_eq!(
            parse_playlists(include_str!("../assets/mock/playlists.tsv")).len(),
            5
        );
    }

    #[test]
    fn parses_a_card() {
        let cards = parse_cards("Mix 1\tHanabi Club and more\tsea.png");
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].title, "Mix 1");
        assert_eq!(cards[0].subtitle, "Hanabi Club and more");
        assert_eq!(cards[0].cover, "sea.png");
    }

    #[test]
    fn reads_the_sample_cards() {
        assert_eq!(
            parse_cards(include_str!("../assets/mock/recents.tsv")).len(),
            6
        );
        assert_eq!(
            parse_cards(include_str!("../assets/mock/mixes.tsv")).len(),
            5
        );
    }

    #[test]
    fn every_sample_cover_exists() {
        let recents = parse_cards(include_str!("../assets/mock/recents.tsv"));
        let mixes = parse_cards(include_str!("../assets/mock/mixes.tsv"));
        for card in recents.iter().chain(&mixes) {
            assert!(cover_path(&card.cover).exists(), "missing: {}", card.cover);
        }
    }

    #[test]
    fn parses_a_timed_line_to_the_millisecond() {
        let lines = parse_lrc("[00:30.64] Like the legend of the phoenix");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].start_ms, 30_640);
        assert_eq!(lines[0].text, "Like the legend of the phoenix");
    }

    #[test]
    fn reads_tenths_hundredths_and_thousandths() {
        assert_eq!(parse_lrc("[01:10.5] a")[0].start_ms, 70_500);
        assert_eq!(parse_lrc("[01:10.05] a")[0].start_ms, 70_050);
        assert_eq!(parse_lrc("[01:10.123] a")[0].start_ms, 70_123);
        assert_eq!(parse_lrc("[01:10] a")[0].start_ms, 70_000);
    }

    #[test]
    fn skips_metadata_and_broken_times() {
        assert!(parse_lrc("[ar:Los Satélites]").is_empty());
        assert!(parse_lrc("[xx:10.00] hola").is_empty());
        assert!(parse_lrc("[01:10.x0] hola").is_empty());
        assert!(parse_lrc("[01:10.00]   ").is_empty());
        assert!(parse_lrc("no brackets at all").is_empty());
    }

    #[test]
    fn sorts_lines_that_are_out_of_order() {
        let lines = parse_lrc("[01:16.00] b\n[01:10.00] a");
        assert_eq!(lines[0].text, "a");
        assert_eq!(lines[1].text, "b");
    }

    #[test]
    fn reads_the_sample_file_in_order() {
        let lines = parse_lrc(include_str!("../assets/mock/luz-de-neon.lrc"));
        assert_eq!(lines.len(), 14);
        assert!(
            lines
                .windows(2)
                .all(|pair| pair[0].start_ms <= pair[1].start_ms)
        );
    }
}
