//! The colors of the interface, in Encore's own color type.

use std::sync::RwLock;

use crate::color::Rgba;

/// The colors of the interface. Themes swap it while the app runs (see `themes.rs`); styles
/// read it when they are drawn, so a new palette shows on the next frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub sidebar: Rgba,
    pub center: Rgba,
    pub lyrics: Rgba,
    pub player: Rgba,
    /// Placeholder squares behind covers that have not loaded.
    pub hero: Rgba,
    pub text: Rgba,
    pub text_secondary: Rgba,
    pub text_dim: Rgba,
    pub accent: Rgba,
    /// The color of hover tints and lines: white on dark themes, black on light ones.
    pub ink: Rgba,
    /// Whether the library's own widgets (scrollbars, text fields) should use their light look.
    pub light: bool,
}

/// Encore's own dark palette, the default.
pub const ENCORE: Palette = Palette {
    sidebar: Rgba::from_rgb8(0x13, 0x13, 0x15),
    center: Rgba::from_rgb8(0x19, 0x19, 0x1c),
    lyrics: Rgba::from_rgb8(0x15, 0x15, 0x17),
    player: Rgba::from_rgb8(0x16, 0x16, 0x19),
    hero: Rgba::from_rgb8(0x24, 0x24, 0x24),
    text: Rgba::from_rgb8(0xf3, 0xf3, 0xf5),
    text_secondary: Rgba::from_rgb8(0x9b, 0x9b, 0xa4),
    text_dim: Rgba::from_rgb8(0x5f, 0x5f, 0x68),
    accent: Rgba::from_rgb8(0xff, 0x44, 0x59),
    ink: Rgba::WHITE,
    light: false,
};

/// The palette in use. A global because the interface's style closures have no way to receive it, and
/// every view reads it while only the appearance settings write it.
static PALETTE: RwLock<Palette> = RwLock::new(ENCORE);

/// The palette in use.
pub fn palette() -> Palette {
    PALETTE.read().map(|palette| *palette).unwrap_or(ENCORE)
}

/// Switches the palette; the next frame draws with it.
pub fn set_palette(palette: Palette) {
    if let Ok(mut current) = PALETTE.write() {
        *current = palette;
    }
}
