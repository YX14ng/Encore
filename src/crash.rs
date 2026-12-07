//! What Encore was doing when it crashed. A panic anywhere (the window, a download, a thread of
//! its own) is written to `crash.log` in the cache, with Encore's version and where it happened,
//! before Rust's own report on the terminal. On Windows there is no terminal, so this is the only
//! trace. It starts over like the other records (see `notes`).

use std::backtrace::Backtrace;
use std::panic::PanicHookInfo;

const NAME: &str = "crash.log";

/// Writes every panic to `crash.log`, then lets Rust report it as before.
pub fn install() {
    let rust_report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        crate::notes::append(NAME, &entry(info));
        rust_report(info);
    }));
}

/// The record of one panic: when, which version, which thread, what and where, and the calls
/// that led there.
fn entry(info: &PanicHookInfo<'_>) -> String {
    let message = info
        .payload()
        .downcast_ref::<&str>()
        .map(|text| (*text).to_string())
        .or_else(|| info.payload().downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "(no message)".to_string());
    let place = info.location().map_or_else(
        || "(unknown place)".to_string(),
        |location| format!("{}:{}", location.file(), location.line()),
    );
    let thread = std::thread::current();
    format_entry(
        &chrono::Local::now()
            .format("%Y-%m-%d %H:%M:%S%.3f")
            .to_string(),
        thread.name().unwrap_or("unnamed"),
        &message,
        &place,
        &Backtrace::force_capture().to_string(),
    )
}

fn format_entry(time: &str, thread: &str, message: &str, place: &str, calls: &str) -> String {
    format!(
        "{time} Encore {version} ({os}) panicked in thread '{thread}' at {place}:\n{message}\n{calls}\n",
        version = env!("CARGO_PKG_VERSION"),
        os = std::env::consts::OS,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_says_what_where_and_which_version() {
        let entry = format_entry(
            "2026-12-07 10:00:00.000",
            "main",
            "index out of bounds",
            "src/queue.rs:42",
            "   0: encore::queue::next",
        );
        assert!(entry.starts_with("2026-12-07 10:00:00.000 Encore "));
        assert!(entry.contains(env!("CARGO_PKG_VERSION")));
        assert!(entry.contains("thread 'main' at src/queue.rs:42:\nindex out of bounds\n"));
        assert!(entry.ends_with("   0: encore::queue::next\n"));
    }
}
