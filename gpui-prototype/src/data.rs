//! The made-up songs, mixes and playlists of `assets/mock`, read as Encore reads them.

use gpui::Rgba;

use crate::assets;

pub struct Playlist {
    pub name: String,
    pub color: Rgba,
}

pub struct Card {
    pub title: String,
    pub subtitle: String,
    pub cover: String,
}

pub struct Track {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: u32,
    pub cover: String,
    pub lyrics: Option<String>,
}

pub struct LyricLine {
    pub start_ms: u32,
    pub text: String,
}

/// Everything the prototype shows.
pub struct Sample {
    pub playlists: Vec<Playlist>,
    pub recents: Vec<Card>,
    pub mixes: Vec<Card>,
    pub tracks: Vec<Track>,
}

impl Sample {
    pub fn load() -> anyhow::Result<Self> {
        let read = |name: &str| std::fs::read_to_string(assets::dir().join("mock").join(name));
        Ok(Self {
            playlists: read("playlists.tsv")?
                .lines()
                .filter_map(playlist)
                .collect(),
            recents: read("recents.tsv")?.lines().filter_map(card).collect(),
            mixes: read("mixes.tsv")?.lines().filter_map(card).collect(),
            tracks: read("tracks.tsv")?.lines().filter_map(track).collect(),
        })
    }

    /// The synced lyrics of `track`, in time order; lines with a broken time are left out.
    pub fn lyrics(&self, track: &Track) -> Vec<LyricLine> {
        let Some(file) = &track.lyrics else {
            return Vec::new();
        };
        let text =
            std::fs::read_to_string(assets::dir().join("mock").join(file)).unwrap_or_default();
        let mut lines: Vec<LyricLine> = text.lines().filter_map(lyric_line).collect();
        lines.sort_by_key(|line| line.start_ms);
        lines
    }
}

fn fields<const N: usize>(line: &str) -> Option<[&str; N]> {
    let parts: Vec<&str> = line.split('\t').collect();
    parts.try_into().ok()
}

fn playlist(line: &str) -> Option<Playlist> {
    let [name, color] = fields(line)?;
    let hex = u32::from_str_radix(color.strip_prefix('#')?, 16).ok()?;
    Some(Playlist {
        name: name.to_string(),
        color: gpui::rgb(hex),
    })
}

fn card(line: &str) -> Option<Card> {
    let [title, subtitle, cover] = fields(line)?;
    Some(Card {
        title: title.to_string(),
        subtitle: subtitle.to_string(),
        cover: cover.to_string(),
    })
}

fn track(line: &str) -> Option<Track> {
    let [title, artist, album, duration, cover, lyrics] = fields(line)?;
    Some(Track {
        title: title.to_string(),
        artist: artist.to_string(),
        album: album.to_string(),
        duration: duration.parse().ok()?,
        cover: cover.to_string(),
        lyrics: (lyrics != "-").then(|| lyrics.to_string()),
    })
}

/// `[mm:ss.cc]text`; tag lines such as `[ar:...]` have no time and are skipped.
fn lyric_line(line: &str) -> Option<LyricLine> {
    let rest = line.strip_prefix('[')?;
    let (time, text) = rest.split_once(']')?;
    let (minutes, seconds) = time.split_once(':')?;
    let minutes: u32 = minutes.parse().ok()?;
    let seconds: f32 = seconds.parse().ok()?;
    Some(LyricLine {
        start_ms: minutes * 60_000 + (seconds * 1000.0) as u32,
        text: text.trim().to_string(),
    })
}

/// `m:ss`.
pub fn clock(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_sample_data() {
        let sample = Sample::load().expect("sample data");
        assert_eq!(sample.playlists.len(), 5);
        assert_eq!(sample.recents.len(), 6);
        assert_eq!(sample.mixes.len(), 5);
        let lyrics = sample.lyrics(&sample.tracks[0]);
        assert!(
            lyrics
                .windows(2)
                .all(|pair| pair[0].start_ms <= pair[1].start_ms)
        );
        assert!(
            !lyrics.iter().any(|line| line.text.contains("roto")),
            "broken time kept"
        );
    }

    #[test]
    fn formats_the_clock() {
        assert_eq!(clock(93), "1:33");
        assert_eq!(clock(600), "10:00");
    }
}
