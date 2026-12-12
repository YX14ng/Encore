//! Loading the library from YouTube Music, signing in and out, and the copy saved on disk.

use rust_i18n::t;
use rustypipe::client::RustyPipe;

use crate::account::{self, Browser};
use crate::browse;
use crate::playlists::edit;
use crate::profile::{self};
use crate::youtube::{self, SearchTrack, Tile, TileKind};

use super::LibraryData;

/// How many songs of the history to load.
const HISTORY_LIMIT: usize = 500;
/// How many saved and liked songs to load: all of them in practice, so playing them shuffled
/// does not leave the older ones out. It loads in the background, with the saved library on
/// screen meanwhile (about three seconds for a thousand songs).
const SONG_LIMIT: usize = 20_000;
/// How many albums, artists or playlists to load.
const CARD_LIMIT: usize = 200;
/// How many mixes the home screen offers.
const MIX_COUNT: usize = 6;

/// Loads every part of the library at once, following each list past its first page. Parts that
/// fail come back empty; a part that fails on a later page keeps what it already had.
pub async fn load(rp: RustyPipe) -> Result<LibraryData, String> {
    let q = rp.query();
    let (
        profile,
        extras,
        (mut history, mut songs, mut liked, mut albums, mut artists, mut playlists),
    ) = tokio::join!(
        profile::fetch(&rp),
        browse::extras(&rp, CARD_LIMIT),
        async {
            tokio::join!(
                q.music_history(),
                q.music_saved_tracks(),
                q.music_liked_tracks(),
                q.music_saved_albums(),
                q.music_saved_artists(),
                q.music_saved_playlists(),
            )
        }
    );
    if let (Err(error), Err(_), Err(_), Err(_), Err(_), Err(_)) =
        (&history, &songs, &liked, &albums, &artists, &playlists)
    {
        return Err(error.to_string());
    }

    // The history paginator only knows how to fetch one more page at a time.
    let more_history = async {
        if let Ok(page) = &mut history {
            while page.items.len() < HISTORY_LIMIT && matches!(page.extend(&q).await, Ok(true)) {}
        }
    };
    let more_songs = async {
        if let Ok(page) = &mut songs {
            let _ = page.extend_limit(&q, SONG_LIMIT).await;
        }
    };
    let more_liked = async {
        if let Ok(playlist) = &mut liked {
            let _ = playlist.tracks.extend_limit(&q, SONG_LIMIT).await;
        }
    };
    let more_albums = async {
        if let Ok(page) = &mut albums {
            let _ = page.extend_limit(&q, CARD_LIMIT).await;
        }
    };
    let more_artists = async {
        if let Ok(page) = &mut artists {
            let _ = page.extend_limit(&q, CARD_LIMIT).await;
        }
    };
    let more_playlists = async {
        if let Ok(page) = &mut playlists {
            let _ = page.extend_limit(&q, CARD_LIMIT).await;
        }
    };
    tokio::join!(
        more_history,
        more_songs,
        more_liked,
        more_albums,
        more_artists,
        more_playlists
    );

    let history: Vec<SearchTrack> = history
        .map(|page| {
            page.items
                .iter()
                .map(|entry| youtube::track(&entry.item))
                .collect()
        })
        .unwrap_or_default();

    let own_playlists: Vec<String> = playlists
        .as_ref()
        .map(|page| {
            page.items
                .iter()
                .filter(|playlist| edit::is_own(&playlist.id, playlist.channel.is_some()))
                .map(|playlist| playlist.id.clone())
                .collect()
        })
        .unwrap_or_default();
    // YouTube Music gives no owner for the user's own playlists; they are the user's.
    let owner = profile.as_ref().map(|profile| profile.name.clone());
    let playlists: Vec<Tile> = playlists
        .map(|page| {
            page.items
                .iter()
                // "LM" is Liked Music, which already has its own entry in the sidebar.
                .filter(|playlist| playlist.id != "LM")
                .map(|playlist| {
                    let mut tile = youtube::playlist_tile(playlist);
                    if let Some(owner) = &owner
                        && own_playlists.contains(&playlist.id)
                    {
                        tile.subtitle = t!("youtube.playlist_by", owner = owner).into_owned();
                    }
                    tile
                })
                .collect()
        })
        .unwrap_or_default();

    Ok(LibraryData {
        profile,
        mixes: mixes_from(&history, MIX_COUNT),
        history,
        songs: songs
            .map(|page| page.items.iter().map(youtube::track).collect())
            .unwrap_or_default(),
        liked: liked
            .map(|playlist| playlist.tracks.items.iter().map(youtube::track).collect())
            .unwrap_or_default(),
        albums: albums
            .map(|page| page.items.iter().map(youtube::album_tile).collect())
            .unwrap_or_default(),
        artists: artists
            .map(|page| page.items.iter().map(youtube::artist_tile).collect())
            .unwrap_or_default(),
        playlists,
        own_playlists,
        library_artists: extras.artists,
        made_for_you: extras.mixes,
        podcasts: extras.podcasts,
    })
}

/// Mixes for the home screen: a radio for each recent song by a different artist, so the mixes
/// do not all sound alike. YouTube Music's own home feed is not available through rustypipe.
pub fn mixes_from(history: &[SearchTrack], count: usize) -> Vec<Tile> {
    let mut seen_artists = std::collections::HashSet::new();
    history
        .iter()
        .filter(|track| seen_artists.insert(track.artist.clone()))
        .take(count)
        .map(|track| Tile {
            kind: TileKind::Radio,
            id: track.id.clone(),
            title: t!("library.artist_mix", artist = track.artist).into_owned(),
            subtitle: t!("library.based_on", title = track.title).into_owned(),
            image_url: track.cover_url.clone(),
        })
        .collect()
}

/// Signs in with cookies (from a browser or a file) and loads the library.
pub async fn sign_in(
    rp: RustyPipe,
    cookies: Result<String, String>,
) -> Result<LibraryData, String> {
    let cookies = cookies?;
    rp.user_auth_set_cookie_txt(&cookies)
        .await
        .map_err(|error| error.to_string())?;
    load(rp).await
}

/// Reads the session from `browser` through yt-dlp, then signs in.
pub async fn sign_in_with_browser(rp: RustyPipe, browser: Browser) -> Result<LibraryData, String> {
    let cookies = account::read_from_browser(browser)
        .await
        .map_err(|error| error.to_string());
    sign_in(rp, cookies).await
}

/// Signs in with the session made in Encore's sign-in window (a `Cookie` header line).
pub async fn sign_in_with_cookie(rp: RustyPipe, cookie: String) -> Result<LibraryData, String> {
    rp.user_auth_set_cookie(cookie)
        .await
        .map_err(|error| error.to_string())?;
    load(rp).await
}

/// Why a saved session could not be restored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestoreError {
    /// There is no saved session (never signed in, or signed out).
    NoSession,
    /// A session is saved but YouTube no longer accepts it.
    Expired,
    /// The session is saved but checking it failed, for example without a connection.
    Failed(String),
}

/// Restores the session saved by an earlier sign-in and reloads the library.
pub async fn restore(rp: RustyPipe) -> Result<LibraryData, RestoreError> {
    use rustypipe::error::{AuthError, Error};

    // rustypipe answers "not logged in" both without a saved session and when YouTube
    // refuses the saved one; only the second is an expired session.
    let saved = rp.user_auth_cookie_header().is_some();
    match rp.user_auth_check_cookie().await {
        Err(Error::Auth(AuthError::NoLogin)) if saved => return Err(RestoreError::Expired),
        Err(Error::Auth(AuthError::NoLogin)) => return Err(RestoreError::NoSession),
        Err(error) => return Err(RestoreError::Failed(error.to_string())),
        Ok(()) => {}
    }
    load(rp).await.map_err(RestoreError::Failed)
}

fn cache_path() -> std::path::PathBuf {
    crate::platform::data_dir().join("library.json")
}

/// The library saved by the last session, shown at startup while it reloads.
pub fn load_cache() -> Option<LibraryData> {
    crate::store::load(&cache_path())
}

/// Saves the library for the next start. It holds the history, so it goes in the private
/// data folder.
pub fn save_cache(data: &LibraryData) {
    // Tests must never touch the user's settings and data.
    if cfg!(test) {
        return;
    }
    if crate::platform::private_dir(&crate::platform::data_dir()).is_err() {
        return;
    }
    // Without the cache the next start just loads from the network.
    let _ = crate::store::save_private(&cache_path(), data);
}

/// Forgets the saved library (after signing out).
pub fn clear_cache() {
    let _ = std::fs::remove_file(cache_path());
}

/// Forgets the session.
pub async fn sign_out(rp: RustyPipe) {
    // If removing fails there is nothing left to do; the app shows "signed out" either way.
    let _ = rp.user_auth_remove_cookie().await;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: &str, artist: &str) -> SearchTrack {
        SearchTrack {
            artists: Vec::new(),
            id: id.to_string(),
            title: format!("Song {id}"),
            artist: artist.to_string(),
            album: String::new(),
            duration: 0,
            cover_url: None,
            entry: None,
        }
    }

    #[test]
    fn mixes_use_one_song_per_artist() {
        let history = [
            song("a", "Ado"),
            song("b", "Ado"),
            song("c", "Daft Punk"),
            song("d", "Aimer"),
        ];
        let mixes = mixes_from(&history, 2);
        assert_eq!(mixes.len(), 2);
        assert_eq!(mixes[0].id, "a");
        assert_eq!(mixes[0].title, "Ado Mix");
        assert_eq!(mixes[1].id, "c");
        assert!(mixes.iter().all(|mix| mix.kind == TileKind::Radio));
    }
}
