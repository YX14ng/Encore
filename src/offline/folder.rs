//! Moving the downloads to another folder, when the user picks one in the settings. Only
//! Encore's own files move: its lists, its covers and the songs its list of downloads names.
//! Anything else the folder holds (it may be the user's music or videos folder, with files of
//! its own that happen to be named like a video id) stays where it is. Files are
//! renamed when both folders are on the same disk, else copied whole and then deleted, and the
//! list of downloads is merged with any the new folder already holds, so pointing Encore back at
//! an older downloads folder keeps both.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use rust_i18n::t;

use super::{INDEX, PENDING, read_json, write_json};
use crate::youtube::Collection;

/// Moves Encore's files in `from` into `to`. A file `to` already has is kept, and the copy in
/// `from` dropped only when both are the same size.
pub async fn move_downloads(from: PathBuf, to: PathBuf) -> Result<(), String> {
    tokio::task::spawn_blocking(move || move_all(&from, &to))
        .await
        .map_err(|error| error.to_string())?
}

fn move_all(from: &Path, to: &Path) -> Result<(), String> {
    if to.starts_with(from) || from.starts_with(to) {
        return Err(t!("audio.download_folder_inside").into_owned());
    }
    std::fs::create_dir_all(to).map_err(|error| describe(to, &error))?;
    if !from.is_dir() {
        return Ok(());
    }

    let songs = listed_songs(from);
    let index = merged::<Collection>(from, to, INDEX, |collection| collection.id.clone());
    let pending = merged::<String>(from, to, PENDING, String::clone);
    for entry in std::fs::read_dir(from).map_err(|error| describe(from, &error))? {
        let entry = entry.map_err(|error| describe(from, &error))?;
        let name = entry.file_name();
        let path = entry.path();
        if name == IMAGES && path.is_dir() {
            move_images(&path, &to.join(IMAGES))?;
        } else if is_song_file(&name, &songs) && path.is_file() {
            move_file(&path, &to.join(&name))?;
        }
    }
    write_json(&to.join(INDEX), &index)?;
    if !pending.is_empty() {
        write_json(&to.join(PENDING), &pending)?;
    }
    for name in [INDEX, PENDING] {
        // A list that is already gone is fine.
        let _ = std::fs::remove_file(from.join(name));
    }
    // Only an empty folder goes; anything left in it stays where it was.
    let _ = std::fs::remove_dir(from);
    Ok(())
}

/// The list `name` of both folders: `to`'s entries, then those only `from` has.
fn merged<T: serde::Serialize + serde::de::DeserializeOwned>(
    from: &Path,
    to: &Path,
    name: &str,
    key: impl Fn(&T) -> String,
) -> Vec<T> {
    let mut list: Vec<T> = read_json(&to.join(name)).unwrap_or_default();
    let known: HashSet<String> = list.iter().map(&key).collect();
    let moved: Vec<T> = read_json(&from.join(name)).unwrap_or_default();
    list.extend(moved.into_iter().filter(|item| !known.contains(&key(item))));
    list
}

/// The covers folder: only files named like Encore names them.
const IMAGES: &str = "images";

fn move_images(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|error| describe(to, &error))?;
    for entry in std::fs::read_dir(from).map_err(|error| describe(from, &error))? {
        let entry = entry.map_err(|error| describe(from, &error))?;
        let name = entry.file_name();
        let is_cover = name.to_str().is_some_and(|name| {
            name.len() == 16 && name.bytes().all(|byte| byte.is_ascii_hexdigit())
        });
        if is_cover && entry.path().is_file() {
            move_file(&entry.path(), &to.join(&name))?;
        }
    }
    let _ = std::fs::remove_dir(from);
    Ok(())
}

/// The ids of the songs that the list of downloads in `dir` names.
fn listed_songs(dir: &Path) -> HashSet<String> {
    let index: Vec<Collection> = read_json(&dir.join(INDEX)).unwrap_or_default();
    index
        .into_iter()
        .flat_map(|collection| collection.tracks)
        .map(|track| track.id)
        .collect()
}

/// A song Encore downloaded: `<video id>.<audio extension>`, of a song in `songs`.
fn is_song_file(name: &std::ffi::OsStr, songs: &HashSet<String>) -> bool {
    let Some((id, extension)) = name.to_str().and_then(|name| name.rsplit_once('.')) else {
        return false;
    };
    songs.contains(id) && crate::download::AUDIO_EXTENSIONS.contains(&extension)
}

/// Moves a file, keeping whatever `target` already has. When `target` differs in size, the
/// two may be different songs or one may be cut short, so `source` stays where it is.
fn move_file(source: &Path, target: &Path) -> Result<(), String> {
    if let Ok(kept) = target.metadata() {
        let same = source
            .metadata()
            .is_ok_and(|moved| moved.len() == kept.len());
        if same {
            return std::fs::remove_file(source).map_err(|error| describe(source, &error));
        }
        return Ok(());
    }
    if std::fs::rename(source, target).is_ok() {
        return Ok(());
    }
    // Another disk: copy whole, then delete.
    crate::store::copy_atomic(source, target).map_err(|error| describe(target, &error))?;
    std::fs::remove_file(source).map_err(|error| describe(source, &error))
}

fn describe(path: &Path, error: &std::io::Error) -> String {
    t!(
        "audio.download_folder_failed",
        error = format!("{}: {error}", path.display())
    )
    .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::youtube::TileKind;

    fn collection(id: &str) -> Collection {
        with_songs(id, &[])
    }

    fn with_songs(id: &str, songs: &[&str]) -> Collection {
        let song = |id: &&str| crate::youtube::SearchTrack {
            artists: Vec::new(),
            id: (*id).to_string(),
            title: (*id).to_string(),
            artist: String::new(),
            album: String::new(),
            duration: 200,
            cover_url: None,
            entry: None,
        };
        Collection {
            id: id.to_string(),
            kind: TileKind::Playlist,
            title: id.to_string(),
            subtitle: String::new(),
            image_url: None,
            tracks: songs.iter().map(song).collect(),
            artist: None,
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("encore-move-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn moves_songs_covers_and_the_list_merging_what_is_there() {
        let from = scratch("from");
        let to = scratch("to");
        std::fs::create_dir_all(from.join("images")).expect("from");
        std::fs::create_dir_all(&to).expect("to");
        std::fs::write(from.join("aaaaaaaaaaa.webm"), b"a").expect("song");
        std::fs::write(from.join("sssssssssss.webm"), b"new").expect("song");
        std::fs::write(from.join("images").join("00000000000000c1"), b"c").expect("cover");
        std::fs::write(to.join("sssssssssss.webm"), b"had").expect("song");
        let x = with_songs("x", &["aaaaaaaaaaa", "sssssssssss"]);
        write_json(&from.join(INDEX), &vec![x, collection("y")]).expect("index");
        write_json(&from.join(PENDING), &vec!["y".to_string()]).expect("pending");
        write_json(&to.join(INDEX), &vec![collection("y"), collection("z")]).expect("index");

        move_all(&from, &to).expect("moved");

        assert_eq!(std::fs::read(to.join("aaaaaaaaaaa.webm")).expect("a"), b"a");
        assert_eq!(
            std::fs::read(to.join("sssssssssss.webm")).expect("s"),
            b"had"
        );
        assert_eq!(
            std::fs::read(to.join("images").join("00000000000000c1")).expect("c"),
            b"c"
        );
        let index: Vec<Collection> = read_json(&to.join(INDEX)).expect("index");
        let ids: Vec<&str> = index.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["y", "z", "x"]);
        let pending: Vec<String> = read_json(&to.join(PENDING)).expect("pending");
        assert_eq!(pending, ["y"]);
        assert!(!from.exists(), "the old folder is gone once empty");
        let _ = std::fs::remove_dir_all(&to);
    }

    #[test]
    fn only_encore_files_move() {
        let from = scratch("music");
        let to = scratch("elsewhere");
        std::fs::create_dir_all(from.join("images")).expect("from");
        std::fs::create_dir_all(from.join("Album")).expect("album");
        std::fs::write(from.join("Album").join("01.flac"), b"mine").expect("music");
        std::fs::write(from.join("cover.jpg"), b"mine").expect("music");
        std::fs::write(from.join("images").join("holiday.png"), b"mine").expect("photo");
        std::fs::write(from.join("dQw4w9WgXcQ.opus"), b"song").expect("song");
        // Named like a video id, but no download: the user's own video.
        std::fs::write(from.join("Holiday2023.mp4"), b"mine").expect("video");
        let album = with_songs("album", &["dQw4w9WgXcQ", "kkkkkkkkkkk"]);
        write_json(&from.join(INDEX), &vec![album]).expect("index");
        std::fs::create_dir_all(&to).expect("to");
        std::fs::write(to.join("cover.jpg"), b"other").expect("same name");
        std::fs::write(to.join("kkkkkkkkkkk.webm"), b"whole song").expect("song");
        std::fs::write(from.join("kkkkkkkkkkk.webm"), b"cut").expect("song");

        move_all(&from, &to).expect("moved");

        assert_eq!(
            std::fs::read(to.join("dQw4w9WgXcQ.opus")).expect("song"),
            b"song"
        );
        assert_eq!(
            std::fs::read(from.join("Album").join("01.flac")).expect("kept"),
            b"mine"
        );
        assert_eq!(
            std::fs::read(from.join("cover.jpg")).expect("kept"),
            b"mine"
        );
        assert_eq!(
            std::fs::read(from.join("Holiday2023.mp4")).expect("kept"),
            b"mine"
        );
        assert!(!to.join("Holiday2023.mp4").exists());
        assert_eq!(
            std::fs::read(from.join("images").join("holiday.png")).expect("kept"),
            b"mine"
        );
        assert!(!to.join("Album").exists());
        assert_eq!(
            std::fs::read(to.join("cover.jpg")).expect("theirs"),
            b"other"
        );
        assert_eq!(
            std::fs::read(from.join("kkkkkkkkkkk.webm")).expect("not dropped"),
            b"cut",
            "a copy of another size is not deleted"
        );
        let _ = std::fs::remove_dir_all(&from);
        let _ = std::fs::remove_dir_all(&to);
    }

    #[test]
    fn a_folder_inside_the_downloads_is_refused() {
        let from = scratch("outer");
        assert!(move_all(&from, &from.join("inner")).is_err());
        assert!(move_all(&from.join("inner"), &from).is_err());
    }
}
