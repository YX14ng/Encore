//! Tests of the downloads.

use super::*;
use crate::youtube::{SearchTrack, TileKind};

pub(super) fn collection(id: &str, songs: &[&str]) -> Collection {
    Collection {
        id: id.to_string(),
        kind: TileKind::Playlist,
        title: id.to_string(),
        subtitle: String::new(),
        image_url: None,
        tracks: songs
            .iter()
            .map(|song| SearchTrack {
                artists: Vec::new(),
                id: (*song).to_string(),
                title: (*song).to_string(),
                artist: String::new(),
                album: String::new(),
                duration: 0,
                cover_url: None,
                entry: None,
            })
            .collect(),
        artist: None,
    }
}

#[test]
fn image_names_are_stable_and_distinct() {
    assert_eq!(image_file_name(""), "cbf29ce484222325");
    assert_eq!(image_file_name("a"), "af63dc4c8601ec8c");
    assert_ne!(
        image_file_name("https://x/1"),
        image_file_name("https://x/2")
    );
}

#[test]
fn keeps_songs_that_other_downloads_use() {
    let removed = collection("a", &["x", "y", "z"]);
    let others = [collection("b", &["y"])];
    assert_eq!(songs_to_delete(&removed, &others), vec!["x", "z"]);
}

#[test]
fn the_index_round_trips_through_json() {
    let list = vec![collection("a", &["x"]), collection("b", &["y", "z"])];
    let json = serde_json::to_string(&list).expect("serialize");
    let back: Vec<Collection> = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(back, list);
}

pub(super) fn offline_with(collections: Vec<Collection>) -> Offline {
    let mut offline = Offline {
        collections,
        job: None,
        waiting: Vec::new(),
        preparing: HashSet::new(),
        error: None,
        new: None,
        outdated: HashMap::new(),
        missing: HashMap::new(),
        image_index: HashSet::new(),
        asking: None,
        session: None,
        gone: HashSet::new(),
    };
    offline.index_images();
    offline
}

#[test]
fn only_covers_of_downloads_are_wanted() {
    let mut kept = collection("a", &["x"]);
    kept.image_url = Some("https://lh3.googleusercontent.com/a".to_string());
    let mut offline = offline_with(vec![kept]);
    assert!(offline.wants_image("https://lh3.googleusercontent.com/a"));
    assert!(!offline.wants_image("https://lh3.googleusercontent.com/other"));
    let _ = offline.remove("a");
    assert!(!offline.wants_image("https://lh3.googleusercontent.com/a"));
}

#[test]
fn reports_the_state_of_a_collection() {
    let mut offline = offline_with(vec![
        collection("done", &["x"]),
        collection("busy", &["a", "b", "c"]),
        collection("later", &["d"]),
    ]);
    offline.job = Some(Job {
        id: "busy".to_string(),
        next: 1,
        failed: 0,
        in_flight: None,
        in_flight_removed: false,
    });
    offline.waiting.push("later".to_string());
    offline.prepare("asked");
    assert_eq!(offline.state("done"), State::Downloaded);
    assert_eq!(offline.state("other"), State::NotDownloaded);
    assert_eq!(
        offline.state("busy"),
        State::Downloading { done: 1, total: 3 }
    );
    assert_eq!(offline.state("later"), State::Waiting);
    assert_eq!(offline.state("asked"), State::Preparing);
    assert!(offline.is_busy());
}

#[test]
fn the_unfinished_downloads_come_first_in_line() {
    let mut offline = offline_with(vec![collection("a", &[]), collection("b", &[])]);
    offline.job = Some(Job::new("a".to_string()));
    offline.waiting.push("b".to_string());
    assert_eq!(offline.pending(), vec!["a", "b"]);
    // "a" has no songs left: "b" takes its place.
    offline.finish_job();
    assert_eq!(offline.pending(), vec!["b"]);
    offline.finish_job();
    assert!(offline.pending().is_empty());
    assert!(!offline.is_busy());
}

#[test]
fn a_song_leaves_a_download_and_the_download_goes_on_from_the_same_song() {
    let mut offline = offline_with(vec![collection("a", &["x", "y", "z"])]);
    offline.job = Some(Job {
        id: "a".to_string(),
        next: 2,
        failed: 0,
        in_flight: Some("z".to_string()),
        in_flight_removed: false,
    });
    offline.remove_song("a", "x");
    let ids: Vec<&str> = offline
        .get("a")
        .expect("a")
        .tracks
        .iter()
        .map(|t| t.id.as_str())
        .collect();
    assert_eq!(ids, ["y", "z"]);
    assert_eq!(offline.state("a"), State::Downloading { done: 1, total: 2 });
}

#[test]
fn taking_out_the_song_downloading_does_not_skip_the_one_after_it() {
    let mut offline = offline_with(vec![collection("a", &["x", "y", "z"])]);
    offline.job = Some(Job::new("a".to_string()));
    let _ = offline.download_next();
    let _ = offline.track_done("a", "x", Ok(PathBuf::from("x.webm")));
    assert_eq!(offline.state("a"), State::Downloading { done: 1, total: 3 });
    // y is downloading when it is taken out.
    offline.remove_song("a", "y");
    let _ = offline.track_done("a", "y", Ok(PathBuf::from("y.webm")));
    let job = offline.job.as_ref().expect("still downloading");
    assert_eq!(
        job.in_flight.as_deref(),
        Some("z"),
        "z is next, not skipped"
    );
    assert_eq!(offline.state("a"), State::Downloading { done: 1, total: 2 });
    let _ = offline.track_done("a", "z", Ok(PathBuf::from("z.webm")));
    assert_eq!(offline.state("a"), State::Downloaded);
}

#[test]
fn a_second_download_waits_for_the_song_downloading() {
    let mut offline = offline_with(vec![collection("a", &["x", "y"])]);
    offline.job = Some(Job::new("a".to_string()));
    let _ = offline.download_next();
    let queued = offline.start(collection("b", &["z"]));
    assert_eq!(
        queued.units(),
        0,
        "x is still downloading: nothing else starts"
    );
    assert_eq!(offline.state("b"), State::Waiting);
    let next = offline.track_done("a", "x", Ok(PathBuf::from("x.webm")));
    assert_eq!(next.units(), 1, "then y");
    assert_eq!(offline.state("a"), State::Downloading { done: 1, total: 2 });
}

#[test]
fn removing_the_download_in_progress_starts_the_next_from_its_first_song() {
    let mut offline = offline_with(vec![collection("a", &["x", "y"])]);
    offline.job = Some(Job::new("a".to_string()));
    let _ = offline.download_next();
    let _ = offline.start(collection("b", &["z", "w"]));
    let next = offline.remove("a");
    assert_eq!(next.units(), 1, "b starts at once");
    // x comes after its download was removed: it is not taken for b's first song.
    let late = offline.track_done("a", "x", Ok(PathBuf::from("x.webm")));
    assert_eq!(late.units(), 0);
    assert_eq!(offline.state("b"), State::Downloading { done: 0, total: 2 });
    let job = offline.job.as_ref().expect("b downloading");
    assert_eq!(job.in_flight.as_deref(), Some("z"));
}

#[test]
fn songs_that_failed_can_be_downloaded_again() {
    let mut offline = offline_with(vec![collection("a", &["x", "y"])]);
    offline.job = Some(Job::new("a".to_string()));
    let _ = offline.download_next();
    let _ = offline.track_done("a", "x", Err("gone".to_string()));
    let _ = offline.track_done("a", "y", Ok(PathBuf::from("y.webm")));
    assert_eq!(offline.state("a"), State::Incomplete { missing: 1 });
    let again = offline.get("a").cloned().expect("a");
    let _ = offline.start(again);
    assert_eq!(offline.state("a"), State::Downloading { done: 0, total: 2 });
}

#[test]
fn a_download_is_asked_for_when_nothing_or_not_everything_is_downloaded() {
    let mut offline = offline_with(vec![collection("a", &["x"]), collection("b", &["y"])]);
    offline.missing.insert("a".to_string(), 1);
    assert!(offline.can_download("a"), "songs are missing");
    assert!(!offline.can_download("b"), "already downloaded");
    assert!(offline.can_download("c"), "never downloaded");
    offline.prepare("c");
    assert!(!offline.can_download("c"), "already being prepared");
}
