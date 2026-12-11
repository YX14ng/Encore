//! Encore's own icons, fonts and sample data, read from the repository's `assets` folder.

use std::borrow::Cow;
use std::path::PathBuf;

use gpui::{App, AssetSource, SharedString};

/// The repository's `assets` folder.
pub fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets")
}

/// Hands GPUI the SVG icons by their path under `assets`, such as `icons/home.svg`.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        match std::fs::read(dir().join(path)) {
            Ok(bytes) => Ok(Some(Cow::Owned(bytes))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        let entries = std::fs::read_dir(dir().join(path))?;
        Ok(entries
            .filter_map(|entry| entry.ok())
            .map(|entry| format!("{path}/{}", entry.file_name().to_string_lossy()).into())
            .collect())
    }
}

/// Inter, the font Encore draws everything in.
pub fn load_fonts(cx: &mut App) -> anyhow::Result<()> {
    let fonts = ["Inter-Regular.ttf", "Inter-SemiBold.ttf", "Inter-Bold.ttf"]
        .iter()
        .map(|name| std::fs::read(dir().join("fonts").join(name)).map(Cow::Owned))
        .collect::<Result<Vec<_>, _>>()?;
    cx.text_system().add_fonts(fonts)
}

/// The path of an icon, for `svg().path(..)`.
pub fn icon(name: &str) -> SharedString {
    format!("icons/{name}.svg").into()
}

/// A sample cover on disk, for `img(..)`.
pub fn cover(file: &str) -> PathBuf {
    dir().join("covers").join(file)
}
