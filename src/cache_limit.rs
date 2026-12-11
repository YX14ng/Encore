//! Keeps the caches of songs, videos and covers under a size. At start, the files used least
//! recently go first; they download again when needed.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Deletes the least recently used files of each cache until it fits its size. It runs before
/// anything plays, so no file in use goes.
pub fn trim() {
    for (dir, limit) in crate::download::caches() {
        trim_to(&dir, limit);
    }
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
    for (_, size, path) in files {
        if total <= limit {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total -= size;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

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
