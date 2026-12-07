//! Encore 0.9 must keep reading the files it saved: settings, the library, the downloads, the
//! Last.fm queue. `tests/saved-0.9/` holds one of each as 0.9 writes them (with made-up data).
//! Each is read as Encore reads it and written back; every value in the old file must come back
//! the same, so renaming or retyping a field fails here instead of losing a user's settings. New
//! fields are fine: the old file simply has no value for them.

use std::collections::BTreeSet;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

/// Reads `old` as a `T` and checks that writing it back keeps every value of `old`.
fn keeps<T: DeserializeOwned + Serialize>(name: &str, old: &str) {
    let read: T = serde_json::from_str(old)
        .unwrap_or_else(|error| panic!("{name} from Encore 0.9 can no longer be read: {error}"));
    let old: Value = serde_json::from_str(old).expect("the sample is JSON");
    let back = serde_json::to_value(&read).expect("written back");
    if let Err(place) = within(&old, &back, String::new()) {
        panic!("{name} from Encore 0.9 loses {place} when read")
    }
}

/// Whether every value of `old` is in `new` at the same place; `Err` names the first that is not.
fn within(old: &Value, new: &Value, place: String) -> Result<(), String> {
    match (old, new) {
        (Value::Object(old), Value::Object(new)) => old.iter().try_for_each(|(key, value)| {
            let place = format!("{place}.{key}");
            match new.get(key) {
                Some(kept) => within(value, kept, place),
                // A field without a value is the same as one left out.
                None if value.is_null() => Ok(()),
                None => Err(place),
            }
        }),
        (Value::Array(old), Value::Array(new)) if old.len() == new.len() => old
            .iter()
            .zip(new)
            .enumerate()
            .try_for_each(|(index, (old, new))| within(old, new, format!("{place}[{index}]"))),
        (Value::Number(old), Value::Number(new)) if old.as_f64() == new.as_f64() => Ok(()),
        (old, new) if old == new => Ok(()),
        _ => Err(if place.is_empty() {
            "the file".to_string()
        } else {
            place
        }),
    }
}

macro_rules! sample {
    ($name:literal) => {
        ($name, include_str!(concat!("../tests/saved-0.9/", $name)))
    };
}

#[test]
fn settings_from_0_9_are_kept() {
    let (name, old) = sample!("appearance.json");
    keeps::<crate::themes::Appearance>(name, old);
    let (name, old) = sample!("audio.json");
    keeps::<crate::audio_settings::AudioSettings>(name, old);
    let (name, old) = sample!("plugins.json");
    keeps::<crate::plugins::Plugins>(name, old);
    let (name, old) = sample!("together.json");
    keeps::<crate::together::Settings>(name, old);
    let (name, old) = sample!("updates.json");
    keeps::<crate::updater::Settings>(name, old);
}

#[test]
fn the_account_files_from_0_9_are_kept() {
    let (name, old) = sample!("library.json");
    keeps::<crate::library::LibraryData>(name, old);
    let (name, old) = sample!("session.json");
    keeps::<crate::session::SessionLog>(name, old);
    let (name, old) = sample!("disliked.json");
    keeps::<BTreeSet<String>>(name, old);
    let (name, old) = sample!("lastfm-session.json");
    keeps::<crate::lastfm::Session>(name, old);
    let (name, old) = sample!("lastfm-pending.json");
    keeps::<Vec<crate::lastfm::Scrobble>>(name, old);
}

#[test]
fn downloads_from_0_9_are_kept() {
    let (name, old) = sample!("offline-index.json");
    keeps::<Vec<crate::youtube::Collection>>(name, old);
    let (name, old) = sample!("offline-pending.json");
    keeps::<Vec<String>>(name, old);
}

#[test]
fn a_lost_or_changed_value_is_named() {
    let old = serde_json::json!({"a": {"b": [1, 2]}, "c": null});
    assert_eq!(
        within(
            &old,
            &serde_json::json!({"a": {"b": [1, 3]}}),
            String::new()
        ),
        Err(".a.b[1]".to_string())
    );
    assert_eq!(
        within(&old, &serde_json::json!({"a": {}}), String::new()),
        Err(".a.b".to_string())
    );
    let grown = serde_json::json!({"a": {"b": [1.0, 2], "new": true}, "c": null});
    assert_eq!(within(&old, &grown, String::new()), Ok(()));
}
