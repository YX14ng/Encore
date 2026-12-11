//! Encore's dark palette (`src/palette.rs`) and the sizes the iced views use, as GPUI colors.

use gpui::{Hsla, Rgba, rgb};

pub fn sidebar() -> Rgba {
    rgb(0x131315)
}

pub fn center() -> Rgba {
    rgb(0x19191c)
}

pub fn lyrics() -> Rgba {
    rgb(0x151517)
}

pub fn player() -> Rgba {
    rgb(0x161619)
}

pub fn hero() -> Rgba {
    rgb(0x242424)
}

pub fn text() -> Rgba {
    rgb(0xf3f3f5)
}

pub fn text_secondary() -> Rgba {
    rgb(0x9b9ba4)
}

pub fn text_dim() -> Rgba {
    rgb(0x5f5f68)
}

pub fn accent() -> Rgba {
    rgb(0xff4459)
}

/// White at `alpha`: hover and selection backgrounds, lines.
pub fn tint(alpha: f32) -> Hsla {
    gpui::hsla(0.0, 0.0, 1.0, alpha)
}

/// The thin lines between parts.
pub fn line() -> Hsla {
    tint(0.07)
}

/// `color` at `alpha`.
pub fn fade(color: Rgba, alpha: f32) -> Hsla {
    let mut color: Hsla = color.into();
    color.a = alpha;
    color
}

pub const FONT: &str = "Inter";
/// iced lays text out 1.3 times its size tall.
pub const LINE_HEIGHT: f32 = 1.3;

pub const SIDEBAR_WIDTH: f32 = 236.0;
pub const LYRICS_WIDTH: f32 = 300.0;
