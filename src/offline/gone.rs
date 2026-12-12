//! Songs YouTube no longer serves (taken down, made private, blocked): yt-dlp says "Video
//! unavailable" for them. They leave the downloaded collections and are remembered in
//! `gone.json`, beside the downloads, so they are not counted as missing, not tried again, and
//! not taken for songs added to the playlist when it is compared with YouTube Music. The
//! playlist on YouTube Music keeps them.

use std::collections::HashSet;
use std::path::PathBuf;

use crate::download;
use crate::youtube::SearchTrack;

use super::Offline;

const GONE: &str = "gone.json";

fn gone_path() -> PathBuf {
    download::offline_dir().join(GONE)
}

/// The songs found gone so far. A missing or broken file means none.
pub(super) fn load() -> HashSet<String> {
    super::read_json(&gone_path()).unwrap_or_default()
}

/// Whether yt-dlp's `error` says YouTube does not serve the song at all, as opposed to a
/// failure that may pass (the network, a song for Premium members, YouTube asking to sign in).
pub(super) fn is_gone(error: &str) -> bool {
    [
        "Video unavailable",
        "This video has been removed",
        "This video is no longer available",
        "Private video",
    ]
    .iter()
    .any(|said| error.contains(said))
}

impl Offline {
    /// Leaves out of `tracks` the songs found gone.
    pub(super) fn without_gone(&self, tracks: &mut Vec<SearchTrack>) {
        tracks.retain(|track| !self.gone.contains(&track.id));
    }

    pub(super) fn is_gone(&self, song: &str) -> bool {
        self.gone.contains(song)
    }

    /// Song `song` turned out to be gone: it leaves collection `id`, and the download in
    /// progress goes on with the song that takes its place.
    pub(super) fn drop_gone(&mut self, id: &str, song: &str) {
        if self.gone.insert(song.to_string()) {
            crate::playback_log::note(format!(
                "{song} left out of the downloads: YouTube no longer serves it"
            ));
        }
        let Some(collection) = self.collections.iter_mut().find(|kept| kept.id == id) else {
            return;
        };
        let done = self
            .job
            .as_ref()
            .filter(|job| job.id == id)
            .map_or(0, |job| job.next.min(collection.tracks.len()));
        let before = collection.tracks[..done]
            .iter()
            .filter(|track| track.id == song)
            .count();
        collection.tracks.retain(|track| track.id != song);
        if let Some(job) = self.job.as_mut().filter(|job| job.id == id) {
            job.next -= before;
        }
    }

    /// Writes the songs found gone, if any.
    pub(super) fn save_gone(&self) -> Result<(), String> {
        if self.gone.is_empty() {
            return Ok(());
        }
        super::write_json(&gone_path(), &self.gone)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::super::tests::{collection, offline_with};
    use super::super::{Job, State};
    use super::*;

    const GONE_ERROR: &str =
        "ERROR: [youtube] UGtx2euQNKA: Video unavailable. This video is not available";

    #[test]
    fn yt_dlp_says_which_songs_are_gone() {
        assert!(is_gone(GONE_ERROR));
        assert!(!is_gone(
            "ERROR: [youtube] owtCcAis7DE: This video is only available to Music Premium members"
        ));
        assert!(!is_gone("ERROR: unable to download webpage: timed out"));
    }

    #[test]
    fn a_gone_song_leaves_the_download_without_counting_as_missing() {
        let mut offline = offline_with(vec![collection("a", &["x", "y", "z"])]);
        offline.job = Some(Job::new("a".to_string()));
        let _ = offline.download_next();
        let _ = offline.track_done("a", "x", Ok(PathBuf::from("x.webm")));
        let _ = offline.track_done("a", "y", Err(GONE_ERROR.to_string()));
        let job = offline.job.as_ref().expect("still downloading");
        assert_eq!(
            job.in_flight.as_deref(),
            Some("z"),
            "z is next, not skipped"
        );
        assert_eq!(offline.state("a"), State::Downloading { done: 1, total: 2 });
        let _ = offline.track_done("a", "z", Ok(PathBuf::from("z.webm")));
        assert_eq!(offline.state("a"), State::Downloaded, "not Incomplete");

        // Downloading the playlist again leaves it out, and so does comparing it.
        let _ = offline.start(collection("b", &["y", "w"]));
        assert_eq!(offline.get("b").expect("b").tracks.len(), 1);
        offline.checked("a", collection("a", &["x", "y", "z"]).tracks);
        assert_eq!(offline.state("a"), State::Downloaded, "y is not a new song");
    }
}
