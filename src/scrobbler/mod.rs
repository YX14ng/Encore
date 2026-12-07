//! Scrobbling to Last.fm: when a song counts as listened to, the queue of listens waiting to be
//! sent (kept on disk, so nothing is lost offline) and the Last.fm part of the account screen.
//! The API itself lives in `lastfm.rs`.

mod view;

use crate::effect::Effect;
use rust_i18n::t;

use crate::Message;
use crate::lastfm::{self, ApiError, Credentials, Scrobble, Session};
use crate::youtube::SearchTrack;

const SESSION_FILE: &str = "session.json";
const PENDING_FILE: &str = "pending.json";
/// Last.fm's rule: a song counts once half of it, or four minutes, has been heard…
const MAX_REQUIRED: u32 = 240;
/// …and songs this short never count.
const MIN_DURATION: u32 = 30;
/// A jump in the position larger than this is a seek, not listening.
const MAX_STEP: u32 = 3;

/// The seconds of `duration` that must be heard before a song counts, or `None` if it never
/// does. An unknown length (0) needs the full four minutes.
pub fn required_seconds(duration: u32) -> Option<u32> {
    match duration {
        0 => Some(MAX_REQUIRED),
        short if short <= MIN_DURATION => None,
        duration => Some((duration / 2).min(MAX_REQUIRED)),
    }
}

/// How much of the current song has been heard.
#[derive(Debug, Clone)]
pub struct Listen {
    scrobble: Scrobble,
    heard: u32,
    position: u32,
    counted: bool,
}

/// The first credited artist: Last.fm wants one.
fn first_artist(track: &SearchTrack) -> String {
    crate::youtube::artist_list(&track.artist, &track.artists)
        .first()
        .map_or_else(String::new, |name| name.trim().to_string())
}

impl Listen {
    /// A song that started playing at `timestamp` (seconds since 1970).
    pub fn new(track: &SearchTrack, timestamp: i64) -> Self {
        Self {
            scrobble: Scrobble {
                artist: first_artist(track),
                track: track.title.clone(),
                album: track.album.clone(),
                duration: track.duration,
                timestamp,
            },
            heard: 0,
            position: 0,
            counted: false,
        }
    }

    /// Feeds the playback position (seconds) and returns the scrobble the first time enough of
    /// the song has been heard. Seeking does not count as listening.
    pub fn advance(&mut self, position: u32) -> Option<Scrobble> {
        if position > self.position && position - self.position <= MAX_STEP {
            self.heard += position - self.position;
        }
        self.position = position;
        let required = required_seconds(self.scrobble.duration)?;
        if self.counted || self.heard < required {
            return None;
        }
        self.counted = true;
        Some(self.scrobble.clone())
    }
}

/// Whether Encore can scrobble.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// There is no API account yet: the account screen asks for one.
    NeedsKeys,
    SignedOut,
    /// Waiting for the user to approve Encore on the Last.fm page.
    Connecting,
    Connected(Session),
    Failed(String),
}

/// What happens with Last.fm.
#[derive(Debug, Clone)]
pub enum Event {
    /// Connect button: sign in to Last.fm.
    Connect,
    /// The sign-in finished, with the session or why not.
    Connected(Result<lastfm::Session, String>),
    /// Disconnect button.
    Disconnect,
    /// The API key field changed.
    KeyTyped(String),
    /// The shared secret field changed.
    SecretTyped(String),
    /// The button that opens Last.fm's page for making an API account.
    OpenApiPage,
    /// Save and connect: keeps the API account typed in and starts the sign-in.
    SaveKeys,
    /// Forgets the API account (and the session made with it), to enter another one.
    ForgetKeys,
    /// Last.fm answered the "now playing" notice.
    Answered(Result<(), ApiError>),
    /// Last.fm answered a batch of listens.
    Scrobbled(Result<(), ApiError>),
}

/// The Last.fm connection, the song being listened to and the listens not sent yet.
pub struct LastFm {
    credentials: Option<Credentials>,
    /// The API account comes from the environment, so the screen does not offer to change it.
    keys_in_env: bool,
    /// What is typed into the API account fields, and why it was refused.
    form: KeyForm,
    status: Status,
    listen: Option<Listen>,
    pending: Vec<Scrobble>,
    /// How many listens from the front of `pending` are on their way.
    sending: usize,
    /// Last.fm refused a whole batch: listens go one at a time until the queue is empty, so
    /// only the one it refuses is dropped.
    one_by_one: bool,
    last_error: Option<String>,
}

/// The API account fields of the account screen.
#[derive(Debug, Default)]
struct KeyForm {
    api_key: String,
    secret: String,
    error: Option<String>,
}

impl LastFm {
    /// Reads the API account, the saved session and the queue from disk. Without the API
    /// account, the account screen asks for one.
    pub fn load() -> Self {
        let credentials = Credentials::load();
        let status = match (&credentials, lastfm::load::<Session>(SESSION_FILE)) {
            (None, _) => Status::NeedsKeys,
            (Some(_), Some(session)) => Status::Connected(session),
            (Some(_), None) => Status::SignedOut,
        };
        Self {
            credentials,
            keys_in_env: Credentials::in_env(),
            form: KeyForm::default(),
            status,
            listen: None,
            pending: lastfm::load(PENDING_FILE).unwrap_or_default(),
            sending: 0,
            one_by_one: false,
            last_error: None,
        }
    }

    pub fn event(&mut self, event: Event) -> Effect {
        match event {
            Event::Connect => return self.connect(),
            Event::Connected(result) => return self.connected(result),
            Event::Disconnect => self.disconnect(),
            Event::KeyTyped(text) => self.form.api_key = text,
            Event::SecretTyped(text) => self.form.secret = text,
            Event::OpenApiPage => {
                // Tests never open a browser.
                if !cfg!(test) {
                    let _ = crate::platform::open_url(lastfm::API_ACCOUNT_PAGE);
                }
            }
            Event::SaveKeys => return self.save_keys(),
            Event::ForgetKeys => self.forget_keys(),
            Event::Answered(result) => self.answered(result),
            Event::Scrobbled(result) => return self.scrobbled(result),
        }
        Effect::none()
    }

    /// Starts the sign-in: opens the approval page and waits for the user.
    pub fn connect(&mut self) -> Effect {
        let Some(credentials) = self.credentials.clone() else {
            return Effect::none();
        };
        self.status = Status::Connecting;
        Effect::perform(lastfm::connect(credentials), |result| {
            Message::LastFm(Event::Connected(result))
        })
    }

    /// Keeps the session once the user approved Encore and sends what was waiting.
    pub fn connected(&mut self, result: Result<Session, String>) -> Effect {
        match result {
            Ok(session) => {
                if let Err(error) = lastfm::save(SESSION_FILE, &session) {
                    self.last_error =
                        Some(t!("scrobbler.save_session_failed", error = error).into_owned());
                }
                self.status = Status::Connected(session);
                self.flush()
            }
            Err(error) => {
                self.status = Status::Failed(error);
                Effect::none()
            }
        }
    }

    /// Keeps the API account typed in, if it looks like one, and goes straight on to the
    /// sign-in, which opens Last.fm's approval page.
    fn save_keys(&mut self) -> Effect {
        let credentials = match Credentials::entered(&self.form.api_key, &self.form.secret) {
            Ok(credentials) => credentials,
            Err(error) => {
                self.form.error = Some(error);
                return Effect::none();
            }
        };
        if let Err(error) = credentials.save() {
            self.form.error = Some(t!("scrobbler.save_keys_failed", error = error).into_owned());
            return Effect::none();
        }
        self.form = KeyForm::default();
        self.credentials = Some(credentials);
        self.status = Status::SignedOut;
        self.connect()
    }

    /// Forgets the API account entered in Encore and the session made with it. Listens not
    /// sent yet stay queued.
    fn forget_keys(&mut self) {
        Credentials::forget();
        lastfm::remove(SESSION_FILE);
        self.credentials = None;
        self.status = Status::NeedsKeys;
    }

    /// Forgets the session. Listens not sent yet stay queued for the next connection.
    pub fn disconnect(&mut self) {
        lastfm::remove(SESSION_FILE);
        if self.credentials.is_some() {
            self.status = Status::SignedOut;
        }
    }

    /// A new song started: tells Last.fm it is playing now.
    pub fn track_started(&mut self, track: &SearchTrack) -> Effect {
        let listen = Listen::new(track, chrono::Utc::now().timestamp());
        let playing = listen.scrobble.clone();
        self.listen = Some(listen);
        let Some((credentials, key)) = self.signed_in() else {
            return Effect::none();
        };
        Effect::perform(
            lastfm::update_now_playing(credentials, key, playing),
            |result| Message::LastFm(Event::Answered(result)),
        )
    }

    /// The song reached `position`: once it has been heard enough, it is queued and sent.
    pub fn progress(&mut self, position: u32) -> Effect {
        let Some(scrobble) = self
            .listen
            .as_mut()
            .and_then(|listen| listen.advance(position))
        else {
            return Effect::none();
        };
        // Last.fm refuses a listen without an artist or a title.
        if scrobble.artist.is_empty() || scrobble.track.is_empty() {
            return Effect::none();
        }
        self.pending.push(scrobble);
        self.save_pending();
        self.flush()
    }

    /// Sends the oldest waiting listens, unless a batch is already on its way.
    pub fn flush(&mut self) -> Effect {
        if self.pending.is_empty() {
            self.one_by_one = false;
        }
        if self.sending > 0 || self.pending.is_empty() {
            return Effect::none();
        }
        let Some((credentials, key)) = self.signed_in() else {
            return Effect::none();
        };
        let batch: Vec<Scrobble> = self
            .pending
            .iter()
            .take(if self.one_by_one {
                1
            } else {
                lastfm::BATCH_LIMIT
            })
            .cloned()
            .collect();
        self.sending = batch.len();
        Effect::perform(lastfm::scrobble(credentials, key, batch), |result| {
            Message::LastFm(Event::Scrobbled(result))
        })
    }

    /// A batch was sent (or not). Sent and refused listens leave the queue; listens that failed
    /// for a passing reason stay for the next try.
    pub fn scrobbled(&mut self, result: Result<(), ApiError>) -> Effect {
        let sent = std::mem::take(&mut self.sending);
        let keep = result
            .as_ref()
            .is_err_and(|error| error.is_temporary() || error.is_invalid_session());
        // One bad listen makes Last.fm refuse the batch it came in; the others are tried alone.
        let find_the_bad_one = result.is_err() && !keep && sent > 1;
        if find_the_bad_one {
            self.one_by_one = true;
        } else if !keep {
            self.pending.drain(..sent.min(self.pending.len()));
            self.save_pending();
        }
        match result {
            Ok(()) => {
                self.last_error = None;
                self.flush()
            }
            Err(_) if find_the_bad_one => self.flush(),
            Err(error) => {
                self.answered(Err(error));
                Effect::none()
            }
        }
    }

    /// Notes a failed request; a revoked session means connecting again.
    pub fn answered(&mut self, result: Result<(), ApiError>) {
        let Err(error) = result else {
            return;
        };
        if error.is_invalid_session() {
            lastfm::remove(SESSION_FILE);
            self.status = Status::Failed(t!("scrobbler.session_revoked").into_owned());
        }
        self.last_error = Some(error.to_string());
    }

    fn signed_in(&self) -> Option<(Credentials, String)> {
        match (&self.credentials, &self.status) {
            (Some(credentials), Status::Connected(session)) => {
                Some((credentials.clone(), session.key.clone()))
            }
            _ => None,
        }
    }

    fn save_pending(&mut self) {
        let saved = if self.pending.is_empty() {
            lastfm::remove(PENDING_FILE);
            Ok(())
        } else {
            lastfm::save(PENDING_FILE, &self.pending)
        };
        if let Err(error) = saved {
            self.last_error = Some(t!("scrobbler.save_queue_failed", error = error).into_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(duration: u32) -> SearchTrack {
        SearchTrack {
            artists: Vec::new(),
            id: "id".to_string(),
            title: "Usseewa".to_string(),
            artist: "Ado, Someone".to_string(),
            album: "Kyougen".to_string(),
            duration,
            cover_url: None,
            entry: None,
        }
    }

    /// Plays `listen` second by second from its current position up to `to`.
    fn play(listen: &mut Listen, to: u32) -> Option<Scrobble> {
        let mut scrobble = None;
        for position in listen.position + 1..=to {
            scrobble = scrobble.or(listen.advance(position));
        }
        scrobble
    }

    #[test]
    fn needs_half_the_song_or_four_minutes() {
        assert_eq!(required_seconds(200), Some(100));
        assert_eq!(required_seconds(600), Some(240));
        assert_eq!(required_seconds(0), Some(240));
        assert_eq!(required_seconds(30), None);
        assert_eq!(required_seconds(31), Some(15));
    }

    #[test]
    fn scrobbles_once_after_half_the_song() {
        let mut listen = Listen::new(&track(200), 1_700_000_000);
        assert_eq!(play(&mut listen, 99), None);
        let scrobble = play(&mut listen, 100).expect("counts at half");
        assert_eq!(scrobble.artist, "Ado");
        assert_eq!(scrobble.timestamp, 1_700_000_000);
        assert_eq!(play(&mut listen, 200), None, "counted twice");
    }

    #[test]
    fn a_first_artist_with_a_comma_is_scrobbled_whole() {
        let mut song = track(200);
        song.artist = "Tyler, The Creator, Kali Uchis".to_string();
        song.artists = vec!["Tyler, The Creator".to_string(), "Kali Uchis".to_string()];
        assert_eq!(Listen::new(&song, 0).scrobble.artist, "Tyler, The Creator");
    }

    #[test]
    fn seeking_ahead_is_not_listening() {
        let mut listen = Listen::new(&track(200), 0);
        assert_eq!(listen.advance(150), None);
        assert_eq!(play(&mut listen, 200), None);
        assert_eq!(listen.heard, 50);
    }

    #[test]
    fn a_refused_batch_is_tried_one_listen_at_a_time() {
        let mut lastfm = LastFm::load();
        let scrobble = Listen::new(&track(200), 0).scrobble;
        lastfm.pending = vec![scrobble.clone(), scrobble.clone(), scrobble];
        let refused = || ApiError::Api {
            code: 6,
            message: "Invalid parameters".to_string(),
        };
        lastfm.sending = 3;
        let _ = lastfm.scrobbled(Err(refused()));
        assert_eq!(lastfm.pending.len(), 3, "none dropped for one bad listen");
        assert!(lastfm.one_by_one);
        lastfm.sending = 1;
        let _ = lastfm.scrobbled(Err(refused()));
        assert_eq!(lastfm.pending.len(), 2, "the refused one alone goes");
        lastfm.pending.clear();
        let _ = lastfm.flush();
        assert!(!lastfm.one_by_one);
    }

    #[test]
    fn listens_without_an_artist_are_not_queued() {
        let mut lastfm = LastFm::load();
        let mut nameless = track(200);
        nameless.artist = String::new();
        lastfm.listen = Some(Listen::new(&nameless, 0));
        for position in 1..=200 {
            let _ = lastfm.progress(position);
        }
        assert!(lastfm.pending.is_empty());
    }

    #[test]
    fn an_api_account_typed_in_signs_in_at_once() {
        let mut lastfm = LastFm::load();
        let _ = lastfm.event(Event::ForgetKeys);
        assert_eq!(lastfm.status, Status::NeedsKeys);
        let key = "0123456789abcdef0123456789abcdef";
        let _ = lastfm.event(Event::KeyTyped(key.to_string()));
        let _ = lastfm.event(Event::SecretTyped("too short".to_string()));
        let _ = lastfm.event(Event::SaveKeys);
        assert_eq!(
            lastfm.status,
            Status::NeedsKeys,
            "a wrong secret is not kept"
        );
        assert!(lastfm.form.error.is_some());
        let _ = lastfm.event(Event::SecretTyped(key.to_string()));
        let _ = lastfm.event(Event::SaveKeys);
        assert_eq!(lastfm.status, Status::Connecting);
        assert!(lastfm.credentials.is_some());
        assert!(lastfm.form.api_key.is_empty() && lastfm.form.error.is_none());
        let _ = lastfm.event(Event::ForgetKeys);
        assert_eq!(lastfm.status, Status::NeedsKeys);
        assert!(lastfm.credentials.is_none());
    }

    #[test]
    fn short_songs_never_count() {
        let mut listen = Listen::new(&track(25), 0);
        assert_eq!(play(&mut listen, 25), None);
    }
}
