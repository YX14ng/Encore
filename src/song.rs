//! The track shown in the player bar, whether it is sample data or a real search result.

use crate::mock::{self, Track};
use crate::youtube::SearchTrack;

/// What the player bar needs to show a track.
pub struct Song {
    pub title: String,
    pub artist: String,
    /// The artists one by one, when known (see `SearchTrack::artists`).
    pub artists: Vec<String>,
    pub album: String,
    pub cover: Option<crate::picture::Picture>,
    /// The cover as a `file://` URL, for the desktop's media controls (MPRIS).
    pub art_url: Option<String>,
}

impl Song {
    /// "Artist · Album", or what of it is known.
    pub fn byline(&self) -> String {
        [self.artist.as_str(), self.album.as_str()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" \u{b7} ")
    }

    /// No song: what the player bar shows before anything plays.
    pub fn nothing() -> Self {
        Self {
            title: String::new(),
            artist: String::new(),
            artists: Vec::new(),
            album: String::new(),
            cover: None,
            art_url: None,
        }
    }

    /// Whether this is no song.
    pub fn is_nothing(&self) -> bool {
        self.title.is_empty()
    }

    /// A sample track, with its cover from `assets/covers/`.
    pub fn from_mock(track: &Track) -> Self {
        Self {
            title: track.title.clone(),
            artist: track.artist.clone(),
            artists: Vec::new(),
            album: track.album.clone(),
            cover: Some(crate::picture::Picture::file(mock::cover_path(
                &track.cover,
            ))),
            art_url: Some(format!(
                "file://{}",
                mock::cover_path(&track.cover).display()
            )),
        }
    }

    /// A track from YouTube Music, with its cover if it was already downloaded.
    pub fn from_search(track: &SearchTrack, cover: Option<crate::picture::Picture>) -> Self {
        Self {
            title: track.title.clone(),
            artist: track.artist.clone(),
            artists: track.artists.clone(),
            album: track.album.clone(),
            cover,
            // Covers are kept on disk once downloaded (see `download::bytes`).
            art_url: track.cover_url.as_deref().map(|url| {
                let path = crate::download::cache_dir()
                    .join("images")
                    .join(crate::offline::image_file_name(url));
                format!("file://{}", path.display())
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_byline_leaves_out_what_is_unknown() {
        let mut song = Song::nothing();
        assert_eq!(song.byline(), "");
        song.artist = "Ado".to_string();
        assert_eq!(song.byline(), "Ado");
        song.album = "Kyougen".to_string();
        assert_eq!(song.byline(), "Ado \u{b7} Kyougen");
    }
}
