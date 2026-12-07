//! Keeping the yt-dlp shipped with the Windows build up to date. YouTube changes often enough to
//! break yt-dlp, and on Linux the system updates it; on Windows Encore ships its own copy next to
//! `encore.exe`, in a folder of the user's, so it asks that copy to update itself (`yt-dlp -U`)
//! once a day, at start, while the window opens. What came of it goes to `playback.log`, where a
//! song that does not download is traced.

use crate::effect::Effect;

/// How often yt-dlp is asked to update itself.
#[cfg_attr(not(windows), allow(dead_code))]
const EVERY: u64 = 24 * 60 * 60;

/// At start: updates the shipped yt-dlp when a day went by since the last time. Elsewhere than
/// on Windows (and in tests) nothing.
pub fn at_start() -> Effect {
    #[cfg(windows)]
    if !cfg!(test) {
        return Effect::discard(update_if_due());
    }
    Effect::none()
}

/// Whether yt-dlp is due for an update, last asked at `last` (seconds since 1970), now `now`. A
/// time ahead of now (a clock set back) counts as due, so a wrong clock cannot stop updates.
#[cfg_attr(not(windows), allow(dead_code))]
fn is_due(last: Option<u64>, now: u64) -> bool {
    last.is_none_or(|last| last > now || now - last >= EVERY)
}

#[cfg(windows)]
async fn update_if_due() {
    use std::time::{SystemTime, UNIX_EPOCH};

    if !crate::platform::is_bundled("yt-dlp") {
        return;
    }
    let dir = crate::platform::cache_dir();
    let stamp = dir.join("yt-dlp-updated");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let last = tokio::fs::read_to_string(&stamp)
        .await
        .ok()
        .and_then(|text| text.trim().parse().ok());
    if !is_due(last, now) {
        return;
    }
    // Noted before asking, so a try that never ends is not repeated at every start.
    let _ = tokio::fs::create_dir_all(&dir).await;
    let _ = tokio::fs::write(&stamp, now.to_string()).await;
    let outcome = match crate::platform::command("yt-dlp").arg("-U").output().await {
        Ok(output) => {
            let text = String::from_utf8_lossy(&output.stdout).into_owned()
                + &String::from_utf8_lossy(&output.stderr);
            text.lines()
                .rev()
                .find(|line| !line.trim().is_empty())
                .unwrap_or("no answer")
                .to_string()
        }
        Err(error) => error.to_string(),
    };
    crate::playback_log::note(format!("yt-dlp -U: {outcome}"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yt_dlp_updates_once_a_day() {
        let now = 1_765_000_000;
        assert!(is_due(None, now), "never updated");
        assert!(!is_due(Some(now - 60), now), "updated a minute ago");
        assert!(is_due(Some(now - EVERY), now), "a day ago");
        assert!(is_due(Some(now + 3_600), now), "a clock set back");
    }
}
