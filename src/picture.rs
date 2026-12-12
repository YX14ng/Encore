//! Images in Encore's own type: covers, profile photos and the blurred backdrop. A picture
//! keeps its bytes and an id that its clones share; the interface library turns it into its
//! own image once, so its cache sees the same image every frame.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use iced::widget::image::Handle;

/// An image, cheap to clone.
#[derive(Clone)]
pub struct Picture(Arc<Inner>);

struct Inner {
    id: u64,
    source: Source,
    /// The iced image, made the first time it is drawn.
    iced: OnceLock<Handle>,
}

/// Where a picture's pixels come from.
pub enum Source {
    /// A PNG, JPEG or WebP file's bytes, decoded when drawn.
    Encoded(Vec<u8>),
    /// A file on disk, read the first time the picture is drawn. Its name needs no extension
    /// (the cache's have none): the format is told from the bytes.
    File(PathBuf),
    /// Pixels already decoded, four bytes each (red, green, blue, alpha).
    Rgba {
        width: u32,
        height: u32,
        pixels: Vec<u8>,
    },
}

impl Picture {
    pub fn encoded(bytes: Vec<u8>) -> Self {
        Self::new(Source::Encoded(bytes))
    }

    pub fn file(path: impl Into<PathBuf>) -> Self {
        Self::new(Source::File(path.into()))
    }

    pub fn rgba(width: u32, height: u32, pixels: Vec<u8>) -> Self {
        Self::new(Source::Rgba {
            width,
            height,
            pixels,
        })
    }

    fn new(source: Source) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self(Arc::new(Inner {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            source,
            iced: OnceLock::new(),
        }))
    }

    /// Tells this picture (and its clones) from every other one.
    pub fn id(&self) -> u64 {
        self.0.id
    }

    pub fn source(&self) -> &Source {
        &self.0.source
    }

    /// The picture as iced draws it, the same handle every time.
    pub fn handle(&self) -> Handle {
        self.0
            .iced
            .get_or_init(|| match &self.0.source {
                Source::Encoded(bytes) => Handle::from_bytes(bytes.clone()),
                // Not `Handle::from_path`: iced opens a path by its extension, and a file
                // without one (every image in the cache) would draw nothing. A file gone since
                // draws nothing too.
                Source::File(path) => Handle::from_bytes(std::fs::read(path).unwrap_or_default()),
                Source::Rgba {
                    width,
                    height,
                    pixels,
                } => Handle::from_rgba(*width, *height, pixels.clone()),
            })
            .clone()
    }
}

impl From<Picture> for Handle {
    fn from(picture: Picture) -> Self {
        picture.handle()
    }
}

impl PartialEq for Picture {
    fn eq(&self, other: &Self) -> bool {
        self.id() == other.id()
    }
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Picture({})", self.id())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_without_an_extension_is_drawn_from_its_bytes() {
        let path = std::env::temp_dir().join(format!("encore-picture-{}", std::process::id()));
        std::fs::write(&path, [1, 2, 3]).expect("write");
        let handle = Picture::file(&path).handle();
        let _ = std::fs::remove_file(&path);
        match handle {
            Handle::Bytes(_, bytes) => assert_eq!(&bytes[..], &[1, 2, 3]),
            other => panic!("not drawn from the bytes: {other:?}"),
        }
    }

    #[test]
    fn clones_share_the_id() {
        let picture = Picture::encoded(vec![1, 2, 3]);
        let copy = picture.clone();
        assert_eq!(picture.id(), copy.id());
        assert_eq!(picture, copy);
        assert_ne!(picture, Picture::encoded(vec![1, 2, 3]));
    }

    #[test]
    fn handle_is_the_same_for_the_same_picture() {
        let picture = Picture::rgba(1, 1, vec![0, 0, 0, 255]);
        assert_eq!(picture.handle().id(), picture.clone().handle().id());
        let other = Picture::rgba(1, 1, vec![0, 0, 0, 255]);
        assert_ne!(picture.handle().id(), other.handle().id());
    }
}
