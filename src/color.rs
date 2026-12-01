//! Colors in Encore's own type, so the palette, the themes and the covers' accents do not
//! depend on the interface library. Channels go from 0 to 1, in sRGB.

use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const BLACK: Self = Self::from_rgb(0.0, 0.0, 0.0);
    pub const WHITE: Self = Self::from_rgb(1.0, 1.0, 1.0);
    pub const TRANSPARENT: Self = Self {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    };

    pub const fn from_rgb(r: f32, g: f32, b: f32) -> Self {
        Self { r, g, b, a: 1.0 }
    }

    pub const fn from_rgb8(r: u8, g: u8, b: u8) -> Self {
        Self::from_rgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
    }

    /// The same color with `alpha` instead of its own.
    pub const fn with_alpha(self, alpha: f32) -> Self {
        Self { a: alpha, ..self }
    }

    /// The same color with its alpha multiplied by `factor`.
    pub fn scale_alpha(self, factor: f32) -> Self {
        self.with_alpha(self.a * factor)
    }
}

/// `#rrggbb` or `#rrggbbaa`, with or without the `#`.
impl FromStr for Rgba {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let hex = text.trim().trim_start_matches('#');
        let channel = |at: usize| {
            hex.get(at..at + 2)
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
                .ok_or_else(|| format!("not a color: {text}"))
        };
        let alpha = match hex.len() {
            6 => 255,
            8 => channel(6)?,
            _ => return Err(format!("not a color: {text}")),
        };
        Ok(Self::from_rgb8(channel(0)?, channel(2)?, channel(4)?)
            .with_alpha(f32::from(alpha) / 255.0))
    }
}

impl From<Rgba> for iced::Color {
    fn from(color: Rgba) -> Self {
        Self::from_rgba(color.r, color.g, color.b, color.a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_hex() {
        assert_eq!(
            "#ff5f6d".parse::<Rgba>(),
            Ok(Rgba::from_rgb8(0xff, 0x5f, 0x6d))
        );
        assert_eq!("00000080".parse::<Rgba>().map(|c| c.a), Ok(128.0 / 255.0));
        assert!("#12345".parse::<Rgba>().is_err());
        assert!("#gg0000".parse::<Rgba>().is_err());
    }

    #[test]
    fn alpha_scales() {
        assert_eq!(Rgba::WHITE.scale_alpha(0.5).a, 0.5);
        assert_eq!(Rgba::WHITE.with_alpha(0.2).r, 1.0);
    }
}
