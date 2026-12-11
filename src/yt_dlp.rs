//! Running yt-dlp: with a time limit, so a download stuck on a dead connection ends, killed
//! along with Encore, and with the session files it reads deleted even when Encore ends first.

use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::Duration;

use rust_i18n::t;

/// How long a connection may stay silent before yt-dlp gives up on it, and how many times it
/// tries again: a dead connection fails in about a minute instead of hanging.
pub const NETWORK_ARGS: [&str; 4] = ["--socket-timeout", "20", "--retries", "3"];

/// The longest yt-dlp may run, even on a connection that only trickles.
const TIME_LIMIT: Duration = Duration::from_secs(10 * 60);

/// Runs yt-dlp as `command` and waits for it. It is killed past the time limit, or when the
/// wait is dropped.
pub async fn output(mut command: tokio::process::Command) -> Result<Output, String> {
    command.kill_on_drop(true);
    match tokio::time::timeout(TIME_LIMIT, command.output()).await {
        Ok(output) => {
            output.map_err(|error| t!("download.ytdlp_not_run", error = error).into_owned())
        }
        Err(_) => Err(t!("download.ytdlp_timed_out").into_owned()),
    }
}

/// The folder of the session files given to yt-dlp, one per run.
pub fn cookies_dir() -> PathBuf {
    crate::platform::data_dir().join("yt-dlp")
}

/// The file yt-dlp copies a browser's cookies into, for every site of that browser.
pub fn browser_cookies_file() -> PathBuf {
    crate::platform::data_dir().join("cookies-from-browser.txt")
}

/// A file with secrets that one yt-dlp run reads or writes. It is deleted when dropped.
pub struct SecretFile(PathBuf);

impl SecretFile {
    pub fn new(path: PathBuf) -> Self {
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for SecretFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Deletes the session files that runs of yt-dlp left behind when Encore ended in the middle of
/// one. Files younger than the time limit may belong to another Encore still running.
pub fn forget_leftover_cookies() {
    forget_older_than(&cookies_dir(), &browser_cookies_file(), TIME_LIMIT);
}

fn forget_older_than(dir: &Path, file: &Path, age: Duration) {
    let files = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .chain([file.to_path_buf()]);
    for path in files {
        let old = std::fs::metadata(&path)
            .and_then(|metadata| metadata.modified())
            .is_ok_and(|modified| modified.elapsed().is_ok_and(|elapsed| elapsed >= age));
        if old {
            let _ = std::fs::remove_file(&path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_file_is_deleted_when_dropped() {
        let dir = crate::platform::data_dir().join("secret-file-test");
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("cookies.txt");
        std::fs::write(&path, "session").expect("write");
        drop(SecretFile::new(path.clone()));
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn leftover_session_files_are_deleted_but_young_ones_stay() {
        let dir = crate::platform::data_dir().join("leftover-cookies-test");
        std::fs::create_dir_all(&dir).expect("dir");
        let run = dir.join("cookies-1-0.txt");
        let browser = dir.join("cookies-from-browser.txt");
        std::fs::write(&run, "session").expect("write");
        std::fs::write(&browser, "every site").expect("write");

        forget_older_than(&dir, &browser, Duration::from_secs(60));
        assert!(run.exists() && browser.exists(), "a run may still use them");
        forget_older_than(&dir, &browser, Duration::ZERO);
        assert!(!run.exists() && !browser.exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
