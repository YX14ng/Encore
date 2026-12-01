//! Sizes in Encore's own type, so the logic does not depend on the interface library.

/// A width and a height in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

impl Size {
    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }
}

impl From<iced::Size> for Size {
    fn from(size: iced::Size) -> Self {
        Self::new(size.width, size.height)
    }
}

impl From<Size> for iced::Size {
    fn from(size: Size) -> Self {
        Self::new(size.width, size.height)
    }
}
