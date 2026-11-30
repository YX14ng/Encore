//! What host and guests say to each other: one JSON object per line. Everything a guest gets
//! comes from another computer, so it is checked before it is used.

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt};

use crate::youtube::SearchTrack;

/// The longest line either side accepts.
pub const MAX_LINE: usize = 16 * 1024;
/// The longest text kept from a message.
const MAX_TEXT: usize = 200;

/// Guest to host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToHost {
    Hello { token: String, name: String },
}

/// Host to guest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToGuest {
    Welcome { host: String },
    Refused { reason: String },
    State(State),
}

/// What the host is playing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    pub track: Option<Track>,
    pub position_ms: u64,
    pub playing: bool,
}

/// A song as the host sends it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    /// The artists one by one; hosts before 0.9.3 do not send them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub artists: Vec<String>,
    pub album: String,
    pub duration: u32,
    pub cover_url: Option<String>,
}

/// The most artists kept of a song from the host.
const MAX_ARTISTS: usize = 20;

impl Track {
    pub fn from_search(track: &SearchTrack) -> Self {
        Self {
            id: track.id.clone(),
            title: track.title.clone(),
            artist: track.artist.clone(),
            artists: track.artists.clone(),
            album: track.album.clone(),
            duration: track.duration,
            cover_url: track.cover_url.clone(),
        }
    }

    /// The song to play, if the id is a real YouTube id. Long texts are cut and a cover that
    /// is not on YouTube's image servers is dropped: the guest downloads it and keeps it.
    pub fn checked(&self) -> Option<SearchTrack> {
        is_video_id(&self.id).then(|| SearchTrack {
            artists: self
                .artists
                .iter()
                .take(MAX_ARTISTS)
                .map(|name| cut(name))
                .collect(),
            id: self.id.clone(),
            title: cut(&self.title),
            artist: cut(&self.artist),
            album: cut(&self.album),
            duration: self.duration.min(24 * 60 * 60),
            cover_url: self
                .cover_url
                .as_ref()
                .filter(|url| is_cover_url(url))
                .cloned(),
            entry: None,
        })
    }
}

/// Whether `url` is an image on the servers YouTube Music's covers come from.
fn is_cover_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://").filter(|_| url.len() <= 1000) else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    !host.contains('@')
        && ["googleusercontent.com", "ytimg.com", "ggpht.com"]
            .iter()
            .any(|domain| {
                host.strip_suffix(domain)
                    .is_some_and(|sub| sub.ends_with('.'))
            })
}

/// Whether `id` looks like a YouTube video id: 11 characters of letters, digits, `_` and `-`.
/// It ends up in a yt-dlp address and a file name, so nothing else may pass.
pub fn is_video_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// A name or a text from the other side, cut to a sane length and without control characters.
pub fn cut(text: &str) -> String {
    text.chars()
        .filter(|character| !character.is_control())
        .take(MAX_TEXT)
        .collect()
}

/// Writes one message as a line.
pub async fn send<W, M>(writer: &mut W, message: &M) -> std::io::Result<()>
where
    W: AsyncWrite + Unpin,
    M: Serialize,
{
    let mut line = serde_json::to_vec(message).map_err(std::io::Error::other)?;
    line.push(b'\n');
    writer.write_all(&line).await?;
    writer.flush().await
}

/// Reads one message. `Ok(None)` means the other side closed the connection; a line that is
/// too long or is not a message is an error.
pub async fn receive<R, M>(reader: &mut R) -> std::io::Result<Option<M>>
where
    R: AsyncBufRead + Unpin,
    M: for<'de> Deserialize<'de>,
{
    let mut line = Vec::new();
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            return Ok(None);
        }
        let (taken, done) = match available.iter().position(|&byte| byte == b'\n') {
            Some(end) => (end + 1, true),
            None => (available.len(), false),
        };
        line.extend_from_slice(&available[..taken]);
        reader.consume(taken);
        if line.len() > MAX_LINE {
            return Err(std::io::Error::other("the message is too long"));
        }
        if done {
            return serde_json::from_slice(&line)
                .map(Some)
                .map_err(std::io::Error::other);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str) -> Track {
        Track {
            artists: Vec::new(),
            id: id.to_string(),
            title: "Usseewa".to_string(),
            artist: "Ado".to_string(),
            album: "Kyougen".to_string(),
            duration: 203,
            cover_url: Some("https://lh3.googleusercontent.com/x".to_string()),
        }
    }

    #[test]
    fn only_real_video_ids_are_played() {
        assert!(track("Qp3b-RXtz4w").checked().is_some());
        for id in [
            "../../etc/x",
            "Qp3b-RXtz4",
            "Qp3b RXtz4w",
            "--exec=rm-x",
            "",
        ] {
            assert!(track(id).checked().is_none(), "{id:?} was accepted");
        }
    }

    #[test]
    fn texts_and_covers_from_the_host_are_tamed() {
        let mut odd = track("Qp3b-RXtz4w");
        odd.title = format!("a\u{7}b{}", "x".repeat(500));
        odd.cover_url = Some("file:///etc/passwd".to_string());
        let checked = odd.checked().expect("valid id");
        assert!(checked.title.starts_with("ab"));
        assert_eq!(checked.title.chars().count(), MAX_TEXT);
        assert_eq!(checked.cover_url, None);
    }

    #[test]
    fn songs_from_older_hosts_come_without_artists_one_by_one() {
        let old = r#"{"id":"Qp3b-RXtz4w","title":"Usseewa","artist":"Ado","album":"Kyougen","duration":203,"cover_url":null}"#;
        let track: Track = serde_json::from_str(old).expect("an older host's song");
        assert!(track.checked().expect("valid").artists.is_empty());
        let mut new = track.clone();
        new.artists = vec!["Ado".to_string(); 50];
        assert_eq!(new.checked().expect("valid").artists.len(), MAX_ARTISTS);
    }

    #[test]
    fn only_youtube_covers_are_downloaded() {
        for url in [
            "https://lh3.googleusercontent.com/abc=w544-h544",
            "https://i.ytimg.com/vi/Qp3b-RXtz4w/hqdefault.jpg",
            "https://yt3.ggpht.com/abc",
        ] {
            assert!(is_cover_url(url), "{url}");
        }
        for url in [
            "http://lh3.googleusercontent.com/abc",
            "https://example.com/huge.iso",
            "https://googleusercontent.com.example.com/x",
            "https://evilytimg.com/x",
            "https://user@i.ytimg.com/x",
        ] {
            assert!(!is_cover_url(url), "{url}");
        }
    }

    #[tokio::test]
    async fn messages_go_through_as_lines() {
        let state = ToGuest::State(State {
            track: Some(track("Qp3b-RXtz4w")),
            position_ms: 61_500,
            playing: true,
        });
        let mut wire = Vec::new();
        send(&mut wire, &state).await.expect("send");
        send(&mut wire, &ToGuest::Welcome { host: "Ana".into() })
            .await
            .expect("send");
        let mut reader = tokio::io::BufReader::new(wire.as_slice());
        assert_eq!(receive(&mut reader).await.expect("read"), Some(state));
        assert!(matches!(
            receive::<_, ToGuest>(&mut reader).await,
            Ok(Some(ToGuest::Welcome { .. }))
        ));
        assert_eq!(receive::<_, ToGuest>(&mut reader).await.expect("end"), None);
    }

    #[tokio::test]
    async fn a_line_without_end_cannot_grow_forever() {
        let flood = vec![b'x'; MAX_LINE + 10];
        let mut reader = tokio::io::BufReader::new(flood.as_slice());
        assert!(receive::<_, ToHost>(&mut reader).await.is_err());
    }
}
