//! Short records of what Encore did, kept in the cache so a problem can be traced afterwards:
//! `playback.log` (songs asked for, downloaded, started, finished) and `session.log` (renewing
//! the YouTube session, signing in again), `files.log` (settings files that could not be read) and `crash.log` (see `crash`).
//! They hold times, song ids and errors, never cookies.
//! Past 256 KB a record starts over, keeping the previous one as `<name>.old`.

use std::io::Write;

const MAX_BYTES: u64 = 256 * 1024;

/// Only the user can read the records: song ids with times are a listening history.
#[cfg(unix)]
const PRIVATE: u32 = 0o600;

/// Adds `event` (its first line) to the record `name`, with the time. A record that cannot be
/// written is skipped: nothing must wait on it.
pub fn write(name: &str, event: impl AsRef<str>) {
    let time = chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
    let line = event.as_ref().lines().next().unwrap_or_default();
    append(name, &format!("{time} {line}\n"));
}

/// Adds `text` as it is to the record `name`, starting it over first when it grew too long.
pub fn append(name: &str, text: &str) {
    if cfg!(test) {
        return;
    }
    let path = crate::platform::cache_dir().join(name);
    if std::fs::metadata(&path).is_ok_and(|metadata| metadata.len() > MAX_BYTES) {
        let _ = std::fs::rename(&path, path.with_extension("log.old"));
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(PRIVATE);
    }
    if let Ok(mut file) = options.open(&path) {
        // Records made before were readable by everyone.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = file.set_permissions(std::fs::Permissions::from_mode(PRIVATE));
        }
        let _ = file.write_all(text.as_bytes());
    }
}

/// Adds `event` to `session.log`.
pub fn session(event: impl AsRef<str>) {
    write("session.log", event);
}
