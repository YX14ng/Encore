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

/// How far the mouse wheel or a touchpad scrolled, down being positive as the library reports
/// it: whole lines for a wheel, pixels for a touchpad.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Scroll {
    Lines(f32),
    Pixels(f32),
}

impl From<iced::mouse::ScrollDelta> for Scroll {
    fn from(delta: iced::mouse::ScrollDelta) -> Self {
        match delta {
            iced::mouse::ScrollDelta::Lines { y, .. } => Self::Lines(y),
            iced::mouse::ScrollDelta::Pixels { y, .. } => Self::Pixels(y),
        }
    }
}
