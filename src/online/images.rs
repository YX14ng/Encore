//! Downloading the images the screens show (covers, pictures, banners) and keeping them.

use crate::Message;
use crate::download;
use crate::effect::Effect;
use crate::youtube;

use super::Online;

/// How long an image whose download failed waits before it is asked for again.
const IMAGE_RETRY_AFTER: std::time::Duration = std::time::Duration::from_secs(30);

impl Online {
    /// Adds images that are already on disk (covers of downloads).
    pub fn seed_images(&mut self, images: Vec<(String, std::path::PathBuf)>) {
        // Read from the file when first drawn: starting up reads none of them.
        for (url, path) in images {
            self.images
                .insert(url.clone(), crate::picture::Picture::file(path));
            self.requested_images.insert(url);
        }
    }

    /// Downloads images again even if they were asked for before (their bytes went missing).
    pub fn refetch_images(&mut self, urls: Vec<String>) -> Effect {
        for url in &urls {
            self.requested_images.remove(url);
            self.failed_images.remove(url);
        }
        self.fetch_images(urls)
    }

    /// Downloads images that were not asked for yet. One that failed lately waits its turn.
    pub fn fetch_images(&mut self, urls: Vec<String>) -> Effect {
        let now = std::time::Instant::now();
        self.failed_images.retain(|_, retry_at| *retry_at > now);
        let tasks: Vec<_> = urls
            .into_iter()
            .filter(|url| !self.failed_images.contains_key(url))
            .filter(|url| self.requested_images.insert(url.clone()))
            .map(|url| {
                Effect::perform(download::bytes(url.clone()), move |bytes| {
                    Message::ImageFetched(url.clone(), bytes)
                })
            })
            .collect();
        Effect::batch(tasks)
    }

    /// Keeps a downloaded image. Returns `true` if it is the cover of the song that is playing.
    pub fn image_fetched(&mut self, url: String, bytes: Result<Vec<u8>, String>) -> bool {
        let Ok(bytes) = bytes else {
            self.requested_images.remove(&url);
            self.failed_images
                .insert(url, std::time::Instant::now() + IMAGE_RETRY_AFTER);
            return false;
        };
        let playing = self
            .playing_track()
            .is_some_and(|track| track.cover_url.as_deref() == Some(url.as_str()))
            || self.large_cover.as_deref() == Some(url.as_str());
        // Once in the disk cache the image is drawn from its file: only what is on screen is
        // in memory (iced's own cache of decoded images), not every image seen since starting.
        let path = download::image_cache_path(&url);
        let picture = if path.is_file() {
            crate::picture::Picture::file(path)
        } else {
            crate::picture::Picture::encoded(bytes)
        };
        self.images.insert(url, picture);
        playing
    }

    /// Whether image `url` was downloaded (and so is in the disk cache).
    pub fn has_image(&self, url: &str) -> bool {
        self.images.contains_key(url)
    }

    /// An image, ready to draw.
    pub fn image(&self, url: &str) -> Option<crate::picture::Picture> {
        self.images.get(url).cloned()
    }

    /// The cover to show for the song playing (`url` is its usual one): the large one once it
    /// is downloaded, else the usual one.
    pub fn playing_cover(&self, url: &str) -> Option<crate::picture::Picture> {
        self.large_cover
            .as_deref()
            .filter(|large| youtube::large_cover(url).as_deref() == Some(*large))
            .and_then(|large| self.image(large))
            .or_else(|| self.image(url))
    }

    /// Downloads the large cover for a song that started with cover `url`, dropping the one of
    /// the song before.
    pub fn fetch_large_cover(&mut self, url: &str) -> Effect {
        let large = youtube::large_cover(url);
        if large == self.large_cover {
            return Effect::none();
        }
        if let Some(old) = self.large_cover.take() {
            self.images.remove(&old);
            self.requested_images.remove(&old);
        }
        self.large_cover = large.clone();
        self.fetch_images(large.into_iter().collect())
    }

    /// Whether `url` is the large cover of the song playing.
    pub fn is_large_cover(&self, url: &str) -> bool {
        self.large_cover.as_deref() == Some(url)
    }
}
