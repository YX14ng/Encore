//! Keeps the caches of songs, videos and covers under a size. At start, the files used least
//! recently go first; they download again when needed.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Deletes the least recently used files of each cache until it fits its size, on a thread of
/// its own so the window does not wait for it. A file used since it was looked at stays.
pub fn trim_in_background() {
    let trim = || {
        for (dir, limit) in crate::download::caches() {
            trim_to(&dir, limit);
        }
    };
    // Without a thread it runs here: an unlikely failure better not lose the trim.
    if std::thread::Builder::new()
        .name("cache-trim".into())
        .spawn(trim)
        .is_err()
    {
        trim();
    }
}

/// Deletes `path` if it was last used at `modified`, as when the folder was read; one played
/// (and marked as used) since stays. Returns whether it went.
fn remove_unless_used(path: &Path, modified: SystemTime) -> bool {
    let unchanged = std::fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .is_ok_and(|now| now == modified);
    unchanged && std::fs::remove_file(path).is_ok()
}

/// Marks `path` as just used, so trimming keeps it longer than the songs not heard in a while.
pub fn mark_used(path: &Path) {
    let _ = File::options()
        .write(true)
        .open(path)
        .and_then(|file| file.set_modified(SystemTime::now()));
}

fn trim_to(dir: &Path, limit: u64) {
    let mut files: Vec<(SystemTime, u64, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let metadata = entry.metadata().ok().filter(std::fs::Metadata::is_file)?;
            Some((metadata.modified().ok()?, metadata.len(), entry.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|(_, size, _)| size).sum();
    files.sort_by_key(|(modified, _, _)| *modified);
    for (modified, size, path) in files {
        if total <= limit {
            break;
        }
        if remove_unless_used(&path, modified) {
            total -= size;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_file_used_after_the_folder_was_read_stays() {
        let path = std::env::temp_dir().join(format!("encore-trim-{}", std::process::id()));
        std::fs::write(&path, [0; 10]).expect("write");
        let then = SystemTime::now() - Duration::from_secs(3600);
        File::options()
            .write(true)
            .open(&path)
            .and_then(|file| file.set_modified(then))
            .expect("age");
        let read_at = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .expect("mtime");
        mark_used(&path);
        assert!(!remove_unless_used(&path, read_at));
        assert!(path.exists());
        let now = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .expect("mtime");
        assert!(remove_unless_used(&path, now));
        assert!(!path.exists());
    }

    #[test]
    fn the_files_used_least_recently_go_first() {
        let dir = crate::platform::cache_dir().join("cache-limit-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let now = SystemTime::now();
        let file = |name: &str, age_days: u64| {
            let path = dir.join(name);
            std::fs::write(&path, [0; 10]).expect("write");
            let file = File::options().write(true).open(&path).expect("open");
            file.set_modified(now - Duration::from_secs(age_days * 86_400))
                .expect("age");
            path
        };
        let oldest = file("oldest.webm", 30);
        let heard_again = file("heard-again.webm", 20);
        let newest = file("newest.webm", 1);
        mark_used(&heard_again);

        trim_to(&dir, 25);
        assert!(!oldest.exists(), "the least recently used goes");
        assert!(heard_again.exists() && newest.exists(), "20 bytes fit");
        trim_to(&dir, 25);
        assert!(
            heard_again.exists() && newest.exists(),
            "nothing more goes once it fits"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
