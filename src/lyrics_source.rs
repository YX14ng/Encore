//! Finding lyrics for a song, from YouTube Music alone: the synced lyrics its phone app shows
//! (line by line, mostly from Musixmatch) when it has them, else the plain lyrics of its Lyrics
//! tab. A disk cache keeps each song's lyrics, so each one is looked up once.
//!
//! rustypipe reads the plain lyrics but has no phone app client, so the synced ones are asked
//! with the same `browse` request the YouTube Music app (`ANDROID_MUSIC`) makes, without the
//! session: lyrics are the same for everyone.

use std::path::PathBuf;

use rustypipe::client::RustyPipe;
use serde_json::{Value, json};

use crate::lyrics::{LyricLine, Lyrics};
use crate::youtube::SearchTrack;

const BROWSE_URL: &str = "https://music.youtube.com/youtubei/v1/browse?prettyPrint=false";
/// The YouTube Music phone app that the synced lyrics are asked as. It only names the client;
/// if YouTube stops answering this version, songs fall back to plain lyrics.
const APP_CLIENT: &str = "ANDROID_MUSIC";
const APP_VERSION: &str = "7.21.50";

/// Finds lyrics for `track`. Never fails: the worst cases are `Lyrics::Missing` (the song has
/// none) and `Lyrics::Failed` (YouTube could not be asked).
pub async fn fetch(track: SearchTrack, rp: Option<RustyPipe>) -> Lyrics {
    let cached = cache_path(&track.id);
    if let Some(lyrics) = std::fs::read_to_string(&cached)
        .ok()
        .and_then(|json| serde_json::from_str::<Lyrics>(&json).ok())
    {
        return lyrics;
    }

    let (lyrics, sure) = match rp {
        Some(rp) => look_up(&rp, &track.id).await,
        None => (Lyrics::Failed, false),
    };

    // Missing and failed lyrics are not cached: a later try may find them. Nor are plain
    // lyrics shown because asking for the synced ones failed.
    if !matches!(lyrics, Lyrics::Missing | Lyrics::Failed)
        && sure
        && let Some(dir) = cached.parent()
        && std::fs::create_dir_all(dir).is_ok()
        && let Ok(json) = serde_json::to_string(&lyrics)
    {
        let _ = crate::store::write_atomic(&cached, json.as_bytes());
    }
    lyrics
}

/// Where lyrics and their translations are kept.
pub(crate) fn cache_dir() -> PathBuf {
    crate::platform::cache_dir().join("lyrics")
}

/// The cache file of a song's lyrics. The ".ytm" keeps lyrics found on LRCLIB by older versions
/// from being shown.
fn cache_path(video_id: &str) -> PathBuf {
    cache_dir().join(format!("{video_id}.ytm.json"))
}

/// The song's synced lyrics, else its plain ones. A song without a Lyrics tab has none.
#[cfg(test)]
pub(crate) async fn from_youtube(rp: &RustyPipe, video_id: &str) -> Option<Lyrics> {
    match look_up(rp, video_id).await {
        (Lyrics::Missing | Lyrics::Failed, _) => None,
        (lyrics, _) => Some(lyrics),
    }
}

/// [`from_youtube`], and whether the answer is sure: plain lyrics found because the synced
/// ones could not be asked for may turn synced on a later try.
async fn look_up(rp: &RustyPipe, video_id: &str) -> (Lyrics, bool) {
    let q = rp.query();
    let Ok(details) = q.music_details(video_id).await else {
        return (Lyrics::Failed, false);
    };
    let Some(lyrics_id) = details.lyrics_id else {
        return (Lyrics::Missing, true);
    };
    let synced = synced(&lyrics_id).await;
    if let Some(Some(lines)) = synced {
        return (Lyrics::Synced(lines), true);
    }
    let Ok(lyrics) = q.music_lyrics(lyrics_id).await else {
        return (Lyrics::Failed, false);
    };
    let plain = Lyrics::Plain(lyrics.body.lines().map(str::to_string).collect());
    (plain, synced.is_some())
}

/// The synced lines behind `lyrics_id` (an "MPLYt…" id), as the phone app gets them: `None`
/// if asking failed, `Some(None)` if the song has none.
async fn synced(lyrics_id: &str) -> Option<Option<Vec<LyricLine>>> {
    let request = json!({ "browseId": lyrics_id });
    let answer = app_browse(request, APP_VERSION, "en").await?;
    // An answer without contents is an error in another shape, not a song without lines.
    answer.get("contents")?;
    let lines = timed_lines(&answer);
    Some((!lines.is_empty()).then_some(lines))
}

/// Sends `request` (a `browse` body without its context) as version `version` of the phone
/// app, asking for YouTube's texts in language `hl`.
pub(crate) async fn app_browse(mut request: Value, version: &str, hl: &str) -> Option<Value> {
    request["context"] = json!({ "client": {
        "clientName": APP_CLIENT,
        "clientVersion": version,
        "androidSdkVersion": 30,
        "hl": hl,
    } });
    crate::http::client()
        .post(BROWSE_URL)
        .json(&request)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?
        .json()
        .await
        .ok()
}

/// The lines of a `timedLyricsModel` answer, each with when it starts.
fn timed_lines(answer: &Value) -> Vec<LyricLine> {
    let Some(Value::Array(items)) = find(answer, "timedLyricsData") else {
        return Vec::new();
    };
    let mut lines: Vec<LyricLine> = items
        .iter()
        .filter_map(|item| {
            let text = item.get("lyricLine")?.as_str()?.trim().to_string();
            let start = item.pointer("/cueRange/startTimeMilliseconds")?;
            // YouTube writes the times as text.
            let start_ms = match start {
                Value::String(text) => text.parse().ok()?,
                other => u32::try_from(other.as_u64()?).ok()?,
            };
            Some(LyricLine { start_ms, text })
        })
        .collect();
    lines.sort_by_key(|line| line.start_ms);
    lines
}

/// The first value under `key`, anywhere in `value`.
pub(crate) fn find<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value {
        Value::Object(map) => map
            .get(key)
            .or_else(|| map.values().find_map(|inner| find(inner, key))),
        Value::Array(items) => items.iter().find_map(|inner| find(inner, key)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_apps_timed_lyrics() {
        let answer = json!({ "contents": { "elementRenderer": { "newElement": { "type": {
            "componentType": { "model": { "timedLyricsModel": { "lyricsData": {
                "timedLyricsData": [
                    { "lyricLine": "We're no strangers to love",
                      "cueRange": { "startTimeMilliseconds": "18870",
                                    "endTimeMilliseconds": "22850" } },
                    { "lyricLine": "\u{266a}",
                      "cueRange": { "startTimeMilliseconds": "0",
                                    "endTimeMilliseconds": "18870" } },
                    { "lyricLine": "broken" },
                ],
                "sourceMessage": "Source: Musixmatch",
            } } } } } } } } });
        let lines = timed_lines(&answer);
        let read: Vec<(u32, &str)> = lines
            .iter()
            .map(|line| (line.start_ms, line.text.as_str()))
            .collect();
        assert_eq!(
            read,
            [(0, "\u{266a}"), (18_870, "We're no strangers to love")]
        );
        assert!(timed_lines(&json!({ "contents": {} })).is_empty());
    }

    /// Asks YouTube Music for a well-known song's lyrics, signed out:
    /// `cargo test -- --ignored finds_synced_lyrics`.
    #[tokio::test]
    #[ignore = "asks YouTube Music"]
    async fn finds_synced_lyrics() {
        let rp = RustyPipe::builder().no_storage().build().expect("client");
        // Rick Astley's "Never Gonna Give You Up", the song.
        let lyrics = from_youtube(&rp, "lYBUbBu4W08").await;
        let lines = lyrics.as_ref().map_or(0, |lyrics| lyrics.synced().len());
        assert!(lines > 20, "{lyrics:?}");
    }
}
