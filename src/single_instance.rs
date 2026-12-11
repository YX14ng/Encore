//! One Encore at a time. Two of them would each read the saved settings, lists and session
//! when they start and write them back whole, the last to save undoing what the other saved.
//! The first to start locks a file in the data folder for as long as it runs; the system lets
//! go of the lock when the process ends, however it ends, so a crash leaves nothing behind.
//! An Encore started while another runs asks that one to show its window, and closes.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};

/// The argument Encore starts itself with after an update: the one that started it is still
/// closing, so its lock is waited for.
pub const RESTARTED: &str = "--restarted";

/// How long an Encore started by another waits for that one to close.
const WAIT_AFTER_RESTART: Duration = Duration::from_secs(10);

/// How often the lock is tried while waiting.
const TRY_EVERY: Duration = Duration::from_millis(100);

/// The locked file, in the data folder. It holds the process id of the Encore that runs.
const LOCK: &str = "encore.lock";

/// What an Encore that starts finds.
pub enum Instance {
    /// No other runs. The lock is held for as long as this value lives.
    Only(#[cfg_attr(not(test), expect(dead_code, reason = "held, never read"))] Option<File>),
    /// Another one runs, as process `pid` if it said so.
    Second { pid: Option<u32> },
}

/// Takes the lock, or finds who has it. `restarted` waits a while for it first.
pub fn claim(restarted: bool) -> Instance {
    let dir = crate::platform::data_dir();
    if crate::platform::private_dir(&dir).is_err() {
        // Nowhere to keep the lock, nor anything two of them could overwrite.
        return Instance::Only(None);
    }
    let wait_until = restarted.then(|| Instant::now() + WAIT_AFTER_RESTART);
    claim_at(&dir.join(LOCK), wait_until)
}

fn claim_at(path: &Path, wait_until: Option<Instant>) -> Instance {
    loop {
        match try_claim(path) {
            Instance::Second { .. } if wait_until.is_some_and(|until| Instant::now() < until) => {
                std::thread::sleep(TRY_EVERY);
            }
            found => return found,
        }
    }
}

fn try_claim(path: &Path) -> Instance {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path);
    let Ok(mut file) = file else {
        // Without the file there is nothing to hold: Encore starts as it always did.
        return Instance::Only(None);
    };
    match file.try_lock() {
        Ok(()) => {
            // Who holds it, so the next one can ask for the window. Unreadable, it only
            // means the window is not asked for.
            let _ = file.set_len(0);
            let _ = write!(file, "{}", std::process::id());
            let _ = file.flush();
            Instance::Only(Some(file))
        }
        Err(TryLockError::WouldBlock) => {
            // Windows does not let a locked file be read; the id is only used on Linux.
            let mut pid = String::new();
            let _ = file.read_to_string(&mut pid);
            Instance::Second {
                pid: pid.trim().parse().ok(),
            }
        }
        // A folder whose files cannot be locked (some network disks).
        Err(TryLockError::Error(_)) => Instance::Only(None),
    }
}

/// Tells the user why this Encore closes: on Linux the one that runs (process `pid`) is asked
/// to show its window, on Windows a message says so.
pub fn hand_over(pid: Option<u32>) {
    eprintln!("Encore is already running.");
    #[cfg(target_os = "linux")]
    if let Some(pid) = pid {
        // No session bus, or that Encore is not on it: nothing more to do.
        let _ = raise(pid);
    }
    #[cfg(not(target_os = "linux"))]
    let _ = pid;
    if cfg!(windows) {
        say_it_runs();
    }
}

/// Asks the Encore running as process `pid` to show its window, through MPRIS.
#[cfg(target_os = "linux")]
fn raise(pid: u32) -> zbus::Result<()> {
    let bus = zbus::blocking::Connection::session()?;
    let player = zbus::blocking::Proxy::new(
        &bus,
        crate::media_keys::bus_name(pid),
        "/org/mpris/MediaPlayer2",
        "org.mpris.MediaPlayer2",
    )?;
    // No answer is waited for: an Encore that hangs must not keep this one around.
    player.call_noreply("Raise", &())
}

/// A message box, in the user's language.
fn say_it_runs() {
    crate::i18n::apply(crate::themes::Appearance::load().language.as_deref());
    let _ = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Info)
        .set_title("Encore")
        .set_description(rust_i18n::t!("update.already_running"))
        .show();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("encore-lock-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("folder");
        dir.join(LOCK)
    }

    #[test]
    fn the_second_one_finds_the_first_and_takes_over_once_it_is_gone() {
        let path = scratch("second");
        let first = try_claim(&path);
        assert!(matches!(first, Instance::Only(Some(_))));

        match try_claim(&path) {
            Instance::Second { pid } => {
                if cfg!(unix) {
                    assert_eq!(pid, Some(std::process::id()), "it says who runs");
                }
            }
            Instance::Only(_) => panic!("two at once"),
        }

        drop(first);
        assert!(matches!(try_claim(&path), Instance::Only(Some(_))));
        let _ = std::fs::remove_dir_all(path.parent().expect("folder"));
    }

    #[test]
    fn a_restarted_one_waits_for_the_one_closing() {
        let path = scratch("restart");
        let closing = try_claim(&path);
        let closes = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(closing);
        });

        // Without waiting, it would find the other still there.
        assert!(matches!(claim_at(&path, None), Instance::Second { .. }));
        let until = Instant::now() + Duration::from_secs(20);
        assert!(matches!(
            claim_at(&path, Some(until)),
            Instance::Only(Some(_))
        ));
        closes.join().expect("closed");
        let _ = std::fs::remove_dir_all(path.parent().expect("folder"));
    }

    #[test]
    fn waiting_ends_when_the_other_one_stays() {
        let path = scratch("stays");
        let _other = try_claim(&path);
        let until = Instant::now() + Duration::from_millis(250);
        assert!(matches!(
            claim_at(&path, Some(until)),
            Instance::Second { .. }
        ));
        let _ = std::fs::remove_dir_all(path.parent().expect("folder"));
    }

    #[test]
    fn a_folder_that_cannot_hold_the_lock_does_not_stop_encore() {
        let missing = std::env::temp_dir()
            .join(format!("encore-lock-none-{}", std::process::id()))
            .join("deeper")
            .join(LOCK);
        assert!(matches!(try_claim(&missing), Instance::Only(None)));
    }
}
