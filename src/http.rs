//! The HTTP client Encore's own requests share (lyrics, covers, Last.fm, SponsorBlock, the
//! updater): one pool of connections, https only, and timeouts, so a connection that stalls
//! fails instead of leaving a screen waiting forever. YouTube's API goes through rustypipe,
//! which has its own.

use std::sync::OnceLock;
use std::time::Duration;

/// Time to open a connection.
const CONNECT_TIME: Duration = Duration::from_secs(10);
/// Time without a byte arriving before a request gives up; a long download that keeps
/// arriving is fine.
const QUIET_TIME: Duration = Duration::from_secs(30);
/// Who is asking, for the services that want every client to say it (GitHub, SponsorBlock).
/// Nothing about the user goes with it. Not on every request: the lyrics come from YouTube's
/// own API, asked as its Android app.
pub const USER_AGENT: &str = concat!("Encore/", env!("CARGO_PKG_VERSION"));

/// The shared client. Cloning it is cheap: the clones share the connections.
pub fn client() -> reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(CONNECT_TIME)
                .read_timeout(QUIET_TIME)
                .https_only(true)
                .build()
                // Building fails only when TLS cannot start, which `Client::new` would not
                // survive either.
                .unwrap_or_default()
        })
        .clone()
}

/// The body of `response`, refused once it passes `max` bytes.
pub async fn bytes_up_to(mut response: reqwest::Response, max: usize) -> Result<Vec<u8>, String> {
    if response
        .content_length()
        .is_some_and(|length| length > max as u64)
    {
        return Err(too_big(max));
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| error.to_string())? {
        if body.len() + chunk.len() > max {
            return Err(too_big(max));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn too_big(max: usize) -> String {
    format!("larger than {} KiB", max / 1024)
}
