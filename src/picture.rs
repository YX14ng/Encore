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
    /// A file on disk.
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
                Source::File(path) => Handle::from_path(path),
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
