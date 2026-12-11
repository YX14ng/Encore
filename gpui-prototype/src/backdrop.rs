//! The blurred cover behind the greeting, made as `src/backdrop.rs` makes it: shrunk to at
//! most 480 wide, then blurred.

use std::path::Path;
use std::sync::Arc;

use gpui::RenderImage;
use image::Frame;
use smallvec::SmallVec;

const MAX_WIDTH: u32 = 480;
const BLUR_SIGMA: f32 = 30.0;

/// The blurred `cover`, or `None` if it cannot be read.
pub fn blurred(cover: &Path) -> Option<Arc<RenderImage>> {
    let cover = image::open(cover).ok()?;
    let (width, height) = shrunk(cover.width(), cover.height());
    let mut pixels = cover
        .resize_exact(width, height, image::imageops::FilterType::Triangle)
        .fast_blur(BLUR_SIGMA)
        .into_rgba8();
    // GPUI draws images as BGRA.
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(SmallVec::from_elem(
        Frame::new(pixels),
        1,
    ))))
}

/// At most `MAX_WIDTH` wide, keeping the shape; small images are left as they are.
fn shrunk(width: u32, height: u32) -> (u32, u32) {
    if width <= MAX_WIDTH {
        return (width.max(1), height.max(1));
    }
    let height = (height as u64 * MAX_WIDTH as u64 / width as u64).max(1) as u32;
    (MAX_WIDTH, height)
}

/// The hour on the user's clock, for the greeting.
pub fn local_hour() -> u32 {
    use chrono::Timelike;
    chrono::Local::now().hour()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shrinks_wide_images_and_keeps_small_ones() {
        assert_eq!(shrunk(1200, 600), (480, 240));
        assert_eq!(shrunk(300, 300), (300, 300));
    }
}
