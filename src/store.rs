//! Encore's JSON files (settings, lists, caches): read whole or not at all, and written whole
//! or not at all. A file is written beside itself and renamed over the old one, so a crash or a
//! full disk never leaves half a file; one that cannot be read anyway (an older Encore wrote
//! something this one does not know) is set aside as `<name>.bad` instead of being overwritten
//! by the defaults at the next save.

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

/// The file at `path`, or `None` if there is none or it cannot be read.
pub fn load<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let json = std::fs::read_to_string(path).ok()?;
    match serde_json::from_str(&json) {
        Ok(value) => Some(value),
        Err(error) => {
            let _ = std::fs::rename(path, with_suffix(path, ".bad"));
            crate::notes::write(
                "files.log",
                format!(
                    "{} could not be read ({error}); kept as .bad",
                    path.display()
                ),
            );
            None
        }
    }
}

/// Saves `value` at `path`, creating its folder.
pub fn save<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    write(path, &json(value)?, false)
}

/// [`save`] for files only the user may read (the session, Last.fm, the library).
pub fn save_private<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    write(path, &json(value)?, true)
}

fn json<T: Serialize>(value: &T) -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(value).map_err(|error| error.to_string())
}

fn write(path: &Path, contents: &[u8], private: bool) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    }
    let result = if private {
        crate::platform::write_private(path, contents)
    } else {
        write_atomic(path, contents)
    };
    result.map_err(|error| format!("{}: {error}", path.display()))
}

/// Writes `contents` to `path` whole or not at all.
pub fn write_atomic(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    let partial = partial_path(path);
    let result = std::fs::write(&partial, contents).and_then(|()| std::fs::rename(&partial, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    result
}

/// Copies `source` to `target` whole or not at all.
pub fn copy_atomic(source: &Path, target: &Path) -> std::io::Result<()> {
    let partial = partial_path(target);
    let result = std::fs::copy(source, &partial).and_then(|_| std::fs::rename(&partial, target));
    if result.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    result
}

/// Where a file is written before it takes its name. Not yt-dlp's `.part`, which a download
/// into the same folder may be using.
pub fn partial_path(path: &Path) -> PathBuf {
    with_suffix(path, ".encore-partial")
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    path.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = crate::platform::cache_dir().join("store").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_saved_file_reads_back_and_leaves_nothing_beside_it() {
        let dir = scratch("round");
        let path = dir.join("list.json");
        save(&path, &vec![1, 2, 3]).expect("saved");
        assert_eq!(load::<Vec<u32>>(&path), Some(vec![1, 2, 3]));
        save(&path, &vec![4]).expect("saved again");
        assert_eq!(load::<Vec<u32>>(&path), Some(vec![4]));
        let names: Vec<_> = std::fs::read_dir(&dir)
            .expect("dir")
            .map(|entry| entry.expect("entry").file_name())
            .collect();
        assert_eq!(names, ["list.json"]);
        assert_eq!(load::<Vec<u32>>(&dir.join("missing.json")), None);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_kept_aside() {
        let dir = scratch("bad");
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("settings.json");
        std::fs::write(&path, "{ half a fi").expect("broken file");
        assert_eq!(load::<Vec<u32>>(&path), None);
        assert!(!path.exists(), "the next save does not overwrite it");
        assert_eq!(
            std::fs::read_to_string(dir.join("settings.json.bad")).expect("kept"),
            "{ half a fi"
        );
    }

    #[test]
    fn a_copy_lands_whole() {
        let dir = scratch("copy");
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::write(dir.join("a"), b"song").expect("source");
        copy_atomic(&dir.join("a"), &dir.join("b")).expect("copied");
        assert_eq!(std::fs::read(dir.join("b")).expect("copy"), b"song");
        assert!(copy_atomic(&dir.join("missing"), &dir.join("c")).is_err());
        assert!(!partial_path(&dir.join("c")).exists());
    }
}
