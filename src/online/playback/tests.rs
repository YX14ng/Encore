//! Tests of the audio player and its queue.

use super::*;
use crate::audio_settings::AudioSettings;

fn track(id: &str) -> SearchTrack {
    SearchTrack {
        artists: Vec::new(),
        id: id.to_string(),
        title: id.to_string(),
        artist: String::new(),
        album: String::new(),
        duration: 200,
        cover_url: None,
        entry: None,
    }
}

#[test]
fn a_cover_that_fails_is_not_asked_for_again_at_once() {
    let mut online = Online::new(&AudioSettings::default());
    let cover = "https://lh3.googleusercontent.com/cover".to_string();
    let mut song = track("aaaaaaaaaaa");
    song.cover_url = Some(cover.clone());
    let _ = online.play_queue(vec![song], 0);

    // The queue's cover is asked for once, however many messages come.
    assert_eq!(online.fetch_queue_covers().units(), 1);
    assert_eq!(online.fetch_queue_covers().units(), 0);

    // It fails (no connection): the next messages do not ask again...
    assert!(!online.image_fetched(cover.clone(), Err("offline".to_string())));
    assert_eq!(online.fetch_queue_covers().units(), 0);
    assert_eq!(online.fetch_images(vec![cover.clone()]).units(), 0);

    // ...until its wait is over.
    online
        .failed_images
        .insert(cover.clone(), std::time::Instant::now());
    assert_eq!(online.fetch_queue_covers().units(), 1);

    // Asking for it by name (its bytes went missing) does not wait.
    let _ = online.image_fetched(cover.clone(), Err("offline".to_string()));
    assert_eq!(online.refetch_images(vec![cover]).units(), 1);
}

#[test]
fn only_the_last_answers_show() {
    let mut online = Online::new(&AudioSettings::default());
    online.searches = 2;
    let old = crate::youtube::SearchPage {
        songs: vec![track("a")],
        ..Default::default()
    };
    let _ = online.search_finished(1, Ok(old));
    assert!(online.page.songs.is_empty(), "an older search is dropped");
    let _ = online.search_finished(2, Ok(Default::default()));
    assert_eq!(online.status, crate::search::Status::Done);

    online.opening = Some("B".to_string());
    assert!(!online.take_opening("A"), "A was left for B");
    assert!(online.take_opening("B"));
    assert!(!online.take_opening("B"), "only once");
}

#[test]
fn a_late_download_is_not_kept_as_the_next_song() {
    let mut online = Online::new(&AudioSettings::default());
    online.queue.replace(
        vec![track("a"), track("b"), track("c")],
        0,
        false,
        &mut fastrand::Rng::with_seed(1),
    );
    online.queue.set_playing(0);
    let song = |name: &str| crate::silence::SongFile {
        path: std::path::PathBuf::from(name),
        trim: Default::default(),
    };
    online.prefetched("c".to_string(), Ok(song("c.webm")));
    assert!(online.next_file.is_none(), "c is not next");
    online.prefetched("b".to_string(), Ok(song("b.webm")));
    assert_eq!(
        online.next_file.as_ref().map(|(id, _)| id.as_str()),
        Some("b")
    );
}

#[test]
fn a_downloading_song_shows_and_hides_the_old_position() {
    let mut online = Online::new(&AudioSettings::default());
    online.queue.replace(
        vec![track("a"), track("b")],
        0,
        false,
        &mut fastrand::Rng::with_seed(1),
    );
    assert!(online.loading_track().is_none());
    online.loading = Some("b".to_string());
    assert_eq!(
        online.loading_track().map(|track| track.id.as_str()),
        Some("b")
    );
    assert!(matches!(online.poll(), Poll::Waiting));
    assert_eq!(online.position_ms(), None);
}

#[test]
fn play_downloads_again_a_song_that_never_came() {
    let mut online = Online::new(&AudioSettings::default());
    online.queue.replace(
        vec![track("a"), track("b")],
        0,
        false,
        &mut fastrand::Rng::with_seed(1),
    );
    let _ = online.play(1);
    let (index, since) = online.loading_started.expect("downloading");
    assert_eq!(index, 1);
    assert!(
        online.restart_if_stuck(since).is_none(),
        "a download that just started is left alone"
    );
    assert!(online.restart_if_stuck(since + STALLED).is_some());
    assert_eq!(online.loading.as_deref(), Some("b"));
    let (_, again) = online.loading_started.expect("downloading again");
    assert!(again >= since);
}

#[test]
fn play_just_resumes_when_nothing_is_stuck() {
    let mut online = Online::new(&AudioSettings::default());
    assert!(online.restart_if_stuck(std::time::Instant::now()).is_none());
}

#[test]
fn songs_added_while_the_first_one_downloads_join_the_queue() {
    let mut online = Online::new(&AudioSettings::default());
    let _ = online.play_queue(vec![track("a"), track("b")], 0);
    assert!(!online.is_active(), "nothing plays yet");

    let _ = online.add_to_queue(track("c"));
    let _ = online.play_next(track("d"));
    let ids = |online: &Online| -> Vec<String> {
        (0..)
            .map_while(|index| online.queue().get(index))
            .map(|track| track.id.clone())
            .collect()
    };
    assert_eq!(
        ids(&online),
        ["a", "b", "c", "d"],
        "the album is still there"
    );
    assert_eq!(
        online.loading_track().map(|track| track.id.as_str()),
        Some("a"),
        "and its first song still comes"
    );

    // With nothing queued, either one plays the song.
    let mut empty = Online::new(&AudioSettings::default());
    let _ = empty.add_to_queue(track("e"));
    assert_eq!(
        empty.loading_track().map(|track| track.id.as_str()),
        Some("e")
    );
}

#[test]
fn play_next_still_works_when_the_song_on_its_way_was_taken_out() {
    let mut online = Online::new(&AudioSettings::default());
    let _ = online.play_queue(vec![track("a"), track("b"), track("c")], 0);
    online.queue.set_playing(0);
    let _ = online.play(1);
    let _ = online.queue_remove(1);

    let _ = online.play_next(track("d"));
    let next = online
        .queue
        .next(false)
        .and_then(|next| online.queue.get(next));
    assert_eq!(next.map(|track| track.id.as_str()), Some("d"));
}

#[test]
fn a_disliked_last_song_gives_way_to_what_autoplay_brings() {
    let mut online = Online::new(&AudioSettings::default());
    assert!(online.autoplay());
    let _ = online.play_queue(vec![track("a"), track("d")], 0);
    // "d" is the one playing, and autoplay was asked for songs like it.
    let _ = online.audio_ready(0, "a", Err("no mpv in tests".to_string()));
    online.stop_at(1);
    online.radio_for = Some("d".to_string());

    online.wait_for_more();
    let _ = online.radio_loaded("d".to_string(), Ok(vec![track("e")]));
    assert_eq!(
        online.loading_track().map(|track| track.id.as_str()),
        Some("e"),
        "the first similar song plays in its place"
    );
    assert!(!online.waits_for_more);
}

#[test]
fn a_disliked_last_song_played_by_hand_is_heard_out() {
    let mut online = Online::new(&AudioSettings::default());
    let _ = online.play_queue(vec![track("a"), track("d")], 0);
    let _ = online.audio_ready(0, "a", Err("no mpv in tests".to_string()));
    online.stop_at(1);
    online.radio_for = Some("d".to_string());

    online.wait_for_more();
    online.set_paused(false);
    let _ = online.radio_loaded("d".to_string(), Ok(vec![track("e")]));
    assert!(online.loading_track().is_none(), "nothing takes its place");
}

#[test]
fn pausing_while_a_song_downloads_starts_it_paused() {
    let mut online = Online::new(&AudioSettings::default());
    let _ = online.play_queue(vec![track("a"), track("b")], 0);
    online.set_paused(true);
    assert!(online.held());
    online.set_paused(false);
    assert!(!online.held(), "play pressed again before it came");
    online.set_paused(true);
    let _ = online.play(1);
    assert!(!online.held(), "picking a song plays it");
}

#[test]
fn a_file_mpv_never_opened_counts_as_failed() {
    let since = std::time::Instant::now();
    let later = since + NOT_OPENED_AFTER;
    assert!(not_opened(Some(since), true, later));
    assert!(!not_opened(Some(since), true, since), "still opening");
    assert!(!not_opened(Some(since), false, later), "it is loaded");
    assert!(!not_opened(None, true, later), "it played and ended");
}
