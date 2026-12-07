//! Reading a session from a browser. YouTube Music only serves the library (history, saved
//! songs, playlists) to requests that carry the session cookies of a signed-in browser. Encore
//! signs in through its own window (`sign_in_window`); as other ways, it asks yt-dlp to read the
//! cookies from the browser the user picks, or reads a cookies.txt, keeps only the YouTube ones
//! and hands them to rustypipe.
//!
//! The cookies give full access to the Google account while they are valid. They stay on this
//! computer, in Encore's data folder, readable only by the user.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rust_i18n::t;

/// A video that has been on YouTube since 2005; yt-dlp needs some URL to run against.
const PROBE_URL: &str = "https://www.youtube.com/watch?v=jNQXAC9IVRw";

/// Signing in and out.
#[derive(Debug, Clone)]
pub enum Event {
    /// Opens the account screen.
    Open,
    /// Opens the sign-in window.
    OpenWindow,
    /// The sign-in window closed: the session's cookies, or why there are none.
    WindowClosed(Result<String, String>),
    /// A sign-in with no window, started by renewal run `.0`, ended: the new session, or why
    /// not.
    SilentSignIn(u64, Result<String, crate::sign_in_window::Silent>),
    /// Signs in with the cookies of a browser.
    SignInWith(Browser),
    /// The cookies.txt path typed on the account screen.
    CookiePathChanged(String),
    /// Signs in with the cookies.txt file typed.
    ImportCookies,
    /// Asks for a cookies.txt with the system's file picker, the only way a Flatpak can read
    /// one outside its own folder.
    PickCookies,
    /// The cookies.txt picked, or `None` if the picker was closed: Encore signs in with it.
    CookiesPicked(Option<String>),
    /// A sign-in finished: the library, or why not.
    SignedIn(Result<crate::library::LibraryData, String>),
    /// The saved session was tried at start.
    Restored(Result<crate::library::LibraryData, crate::library::RestoreError>),
    SignOut,
    SignedOut,
}

/// The browsers Encore can read a YouTube session from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Browser {
    Zen,
    Firefox,
    Chromium,
    Chrome,
    Brave,
}

/// Every browser, with its name, in the order they are offered.
pub const BROWSERS: [(Browser, &str); 5] = [
    (Browser::Zen, "Zen"),
    (Browser::Firefox, "Firefox"),
    (Browser::Chromium, "Chromium"),
    (Browser::Chrome, "Chrome"),
    (Browser::Brave, "Brave"),
];

/// Why reading a browser's session failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    /// The browser has no signed-in YouTube session (yet).
    NoSession,
    /// Something else went wrong: no profile, yt-dlp failed, ...
    Failed(String),
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReadError::NoSession => write!(f, "{}", t!("account.no_session")),
            ReadError::Failed(error) => write!(f, "{error}"),
        }
    }
}

impl Browser {
    /// The value for yt-dlp's `--cookies-from-browser`. Zen is Firefox-based but unknown to
    /// yt-dlp, so it is passed as Firefox with the path of its profile.
    pub fn ytdlp_spec(self, home: &Path) -> Result<String, String> {
        Ok(match self {
            Browser::Zen => format!("firefox:{}", zen_profile(home)?.display()),
            Browser::Firefox => "firefox".to_string(),
            Browser::Chromium => "chromium".to_string(),
            Browser::Chrome => "chrome".to_string(),
            Browser::Brave => "brave".to_string(),
        })
    }
}

pub use crate::platform::{data_dir, private_dir};

/// The folders where Zen keeps its profiles: `~/.config/zen` in recent versions, `~/.zen` in
/// older ones, the same two inside the Flatpak sandbox, and `%APPDATA%\zen` on Windows.
/// Profiles sit right inside them or inside a `Profiles` subfolder.
fn zen_profile_dirs(home: &Path) -> Vec<PathBuf> {
    let roots = [
        home.join(".config/zen"),
        home.join(".zen"),
        home.join(".var/app/app.zen_browser.zen/config/zen"),
        home.join(".var/app/app.zen_browser.zen/.zen"),
        home.join("AppData").join("Roaming").join("zen"),
    ];
    roots
        .iter()
        .flat_map(|root| [root.clone(), root.join("Profiles")])
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect()
}

/// The Zen profile in use: among the profiles that have cookies, the most recently written one.
pub fn zen_profile(home: &Path) -> Result<PathBuf, String> {
    zen_profile_dirs(home)
        .into_iter()
        .filter_map(|profile| {
            let modified = std::fs::metadata(profile.join("cookies.sqlite"))
                .and_then(|metadata| metadata.modified())
                .ok()?;
            Some((modified, profile))
        })
        .max_by_key(|(modified, _): &(SystemTime, PathBuf)| *modified)
        .map(|(_, profile)| profile)
        .ok_or_else(|| t!("account.no_zen_profile").into_owned())
}

/// Keeps the comment header and the `youtube.com` cookies of a Netscape cookies file.
/// HttpOnly cookies are written as `#HttpOnly_.youtube.com\t…`, so they are not comments.
pub fn youtube_only(cookies_txt: &str) -> String {
    cookies_txt
        .lines()
        .filter(|line| {
            if !line.contains('\t') {
                return line.starts_with('#') || line.trim().is_empty();
            }
            let domain = line.split('\t').next().unwrap_or_default();
            let domain = domain.strip_prefix("#HttpOnly_").unwrap_or(domain);
            domain == "youtube.com" || domain.ends_with(".youtube.com")
        })
        .map(|line| format!("{line}\n"))
        .collect()
}

/// Whether a cookies file holds a signed-in YouTube session.
pub fn has_session(cookies_txt: &str) -> bool {
    cookies_txt
        .lines()
        .filter(|line| line.contains('\t'))
        .any(|line| line.split('\t').nth(5) == Some("SAPISID"))
}

/// Reads the YouTube session cookies of `browser` through yt-dlp.
pub async fn read_from_browser(browser: Browser) -> Result<String, ReadError> {
    let home = crate::platform::home_dir()
        .ok_or_else(|| ReadError::Failed(t!("account.home_not_set").into_owned()))?;
    let spec = browser.ytdlp_spec(&home).map_err(ReadError::Failed)?;

    let dir = data_dir();
    private_dir(&dir).map_err(ReadError::Failed)?;
    let raw = dir.join("cookies-from-browser.txt");

    let output = crate::platform::command("yt-dlp")
        .args(["--no-config", "--quiet", "--no-warnings", "--skip-download"])
        .args(["--cookies-from-browser", &spec])
        .arg("--cookies")
        .arg(&raw)
        .arg(PROBE_URL)
        .output()
        .await;

    // The raw file has every cookie of the browser: read what is needed and delete it at once.
    let all = std::fs::read_to_string(&raw);
    let _ = std::fs::remove_file(&raw);

    let output = output.map_err(|error| {
        ReadError::Failed(t!("account.ytdlp_failed", error = error).into_owned())
    })?;
    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(ReadError::Failed(error));
    }
    let cookies = youtube_only(&all.map_err(|error| ReadError::Failed(error.to_string()))?);
    if !has_session(&cookies) {
        return Err(ReadError::NoSession);
    }
    Ok(cookies)
}

/// Opens `url` in the default browser.
pub fn open_in_browser(url: &str) -> Result<(), String> {
    crate::platform::open_url(url)
        .map_err(|error| t!("account.browser_failed", error = error).into_owned())
}

/// Reads a cookies.txt exported by hand (plan B), keeping only the YouTube cookies.
pub fn read_from_file(path: &str) -> Result<String, String> {
    let path = path.trim();
    let path = match path.strip_prefix("~/") {
        Some(rest) => crate::platform::home_dir()
            .map(|home| home.join(rest))
            .ok_or_else(|| t!("account.home_not_set").into_owned())?,
        None => PathBuf::from(path),
    };
    let all =
        std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let cookies = youtube_only(&all);
    if !has_session(&cookies) {
        return Err(t!("account.file_no_session").into_owned());
    }
    Ok(cookies)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "# Netscape HTTP Cookie File\n\
        .youtube.com\tTRUE\t/\tTRUE\t0\tSAPISID\tabc\n\
        #HttpOnly_.youtube.com\tTRUE\t/\tTRUE\t0\t__Secure-3PSID\tdef\n\
        .google.com\tTRUE\t/\tTRUE\t0\tSID\tghi\n\
        .example.com\tTRUE\t/\tFALSE\t0\ttracker\tjkl\n\
        music.youtube.com\tFALSE\t/\tFALSE\t0\tPREF\tmno\n";

    #[test]
    fn keeps_only_youtube_cookies() {
        let kept = youtube_only(SAMPLE);
        assert!(kept.contains("SAPISID"));
        assert!(kept.contains("#HttpOnly_.youtube.com"));
        assert!(kept.contains("music.youtube.com"));
        assert!(!kept.contains("google.com"));
        assert!(!kept.contains("example.com"));
        assert!(kept.starts_with("# Netscape HTTP Cookie File"));
    }

    #[test]
    fn a_session_needs_sapisid() {
        assert!(has_session(&youtube_only(SAMPLE)));
        assert!(!has_session(".youtube.com\tTRUE\t/\tTRUE\t0\tPREF\tx\n"));
    }

    #[test]
    fn zen_is_read_as_a_firefox_profile() {
        let home = std::env::temp_dir().join(format!("encore-zen-test-{}", std::process::id()));
        let old = home.join(".zen").join("old.default");
        let new = home.join(".zen").join("new.default-release");
        std::fs::create_dir_all(&old).expect("old profile");
        std::fs::create_dir_all(&new).expect("new profile");
        std::fs::write(old.join("cookies.sqlite"), b"old").expect("old cookies");
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(new.join("cookies.sqlite"), b"new").expect("new cookies");

        assert_eq!(
            Browser::Zen.ytdlp_spec(&home),
            Ok(format!("firefox:{}", new.display()))
        );
        assert_eq!(Browser::Chrome.ytdlp_spec(&home), Ok("chrome".to_string()));
        std::fs::remove_dir_all(&home).expect("cleanup");
    }

    #[test]
    fn finds_zen_profiles_in_the_xdg_config_folder() {
        let home = std::env::temp_dir().join(format!("encore-zen-xdg-{}", std::process::id()));
        let profile = home.join(".config/zen/abc.Default (release)");
        std::fs::create_dir_all(&profile).expect("profile");
        std::fs::write(profile.join("cookies.sqlite"), b"x").expect("cookies");
        assert_eq!(zen_profile(&home), Ok(profile));
        std::fs::remove_dir_all(&home).expect("cleanup");
    }

    #[test]
    fn zen_without_profiles_is_an_error() {
        let home = std::env::temp_dir().join("encore-no-zen-here");
        assert!(Browser::Zen.ytdlp_spec(&home).is_err());
    }
}
