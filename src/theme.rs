//! Encore's colors and shared styles.

use iced::widget::{button, container, scrollable, slider, svg, text, toggler, tooltip};
use iced::{Background, Color, Font, Theme, border};

/// The app's typeface, bundled in `assets/fonts/`.
pub const INTER: Font = Font::with_name("Inter");
/// Inter in bold, for headings and titles.
pub const BOLD: Font = Font {
    weight: iced::font::Weight::Bold,
    ..INTER
};

pub use crate::palette::palette;

pub fn sidebar_bg() -> Color {
    palette().sidebar.into()
}

pub fn center_bg() -> Color {
    palette().center.into()
}

pub fn lyrics_bg() -> Color {
    palette().lyrics.into()
}

pub fn player_bg() -> Color {
    palette().player.into()
}

pub fn hero() -> Color {
    palette().hero.into()
}

pub fn text_primary() -> Color {
    palette().text.into()
}

pub fn text_secondary() -> Color {
    palette().text_secondary.into()
}

pub fn text_dim() -> Color {
    palette().text_dim.into()
}

pub fn accent() -> Color {
    palette().accent.into()
}

/// Above this luminance an accent is light (yellow, green, Nord's blue): text on it goes dark.
const LIGHT_ACCENT: f32 = 0.4;

/// The text color on the accent: white, or near black on a light accent where white would not
/// read.
pub fn on_accent() -> Color {
    text_on(accent())
}

/// White on a dark or bright `background`, near black on a light one.
fn text_on(background: Color) -> Color {
    let linear = |channel: f32| {
        if channel <= 0.04045 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    };
    let luminance = 0.2126 * linear(background.r)
        + 0.7152 * linear(background.g)
        + 0.0722 * linear(background.b);
    if luminance > LIGHT_ACCENT {
        Color::from_rgb8(0x14, 0x14, 0x17)
    } else {
        Color::WHITE
    }
}

/// Dividers and outlines.
pub fn line() -> Color {
    tint(0.07)
}

/// The ink color (white or black) at `alpha`, for hover and selection tints.
pub fn tint(alpha: f32) -> Color {
    palette().ink.with_alpha(alpha).into()
}

/// A container style with a solid background and Encore's text color.
pub fn panel(background: Color) -> container::Style {
    container::background(background).color(text_primary())
}

/// How much a button that cannot be pressed fades.
pub const DISABLED_ALPHA: f32 = 0.45;

/// `color`, faded like a button that cannot be pressed.
pub fn faded(color: Color) -> Color {
    color.scale_alpha(DISABLED_ALPHA)
}

/// An icon for a button, faded when the button cannot be pressed (`enabled` is false): an
/// icon keeps its own color whatever the button's text color is, and the alpha of that color
/// is not drawn, so the icon itself is made see-through.
pub fn button_icon<'a>(
    bytes: &'static [u8],
    color: Color,
    size: f32,
    enabled: bool,
) -> svg::Svg<'a> {
    let icon = icon(bytes, color, size);
    if enabled {
        icon
    } else {
        icon.opacity(DISABLED_ALPHA)
    }
}

/// A flat button that only shows a background when hovered or selected, and fades when it
/// cannot be pressed.
pub fn flat_button(status: button::Status, selected: bool) -> button::Style {
    let background = if selected {
        Some(Background::Color(tint(0.10)))
    } else if status == button::Status::Hovered {
        Some(Background::Color(tint(0.06)))
    } else {
        None
    };

    let text_color = if status == button::Status::Disabled {
        faded(text_primary())
    } else {
        text_primary()
    };
    button::Style {
        background,
        text_color,
        border: border::rounded(7),
        ..button::Style::default()
    }
}

/// A drop-down like the round outlined buttons beside it: clear, gray while hovered or open.
pub fn pick_list(status: iced::widget::pick_list::Status) -> iced::widget::pick_list::Style {
    use iced::widget::pick_list::Status;
    let lit = matches!(status, Status::Hovered | Status::Opened { .. });
    iced::widget::pick_list::Style {
        text_color: text_primary(),
        placeholder_color: text_dim(),
        handle_color: text_secondary(),
        background: Background::Color(if lit { tint(0.06) } else { Color::TRANSPARENT }),
        border: border::rounded(18).color(line()).width(1),
    }
}

/// The open list of a drop-down, like a song's menu: a raised panel, the hovered choice gray.
pub fn pick_menu() -> iced::overlay::menu::Style {
    iced::overlay::menu::Style {
        background: Background::Color(hero()),
        border: border::rounded(10).color(line()).width(1),
        text_color: text_primary(),
        selected_text_color: text_primary(),
        selected_background: Background::Color(tint(0.10)),
        shadow: iced::Shadow {
            color: Color::BLACK.scale_alpha(0.4),
            offset: iced::Vector::new(0.0, 4.0),
            blur_radius: 16.0,
        },
    }
}

/// A square SVG icon painted in one color.
pub fn icon<'a>(bytes: &'static [u8], color: Color, size: f32) -> svg::Svg<'a> {
    svg(svg::Handle::from_memory(bytes))
        .width(size)
        .height(size)
        .style(move |_, _| svg::Style { color: Some(color) })
}

/// A slim slider like Cider's: a thin rail whose handle shows on hover and while dragging.
pub fn thin_slider(status: slider::Status, fill: Color) -> slider::Style {
    let radius = match status {
        slider::Status::Active => 0.0,
        slider::Status::Hovered | slider::Status::Dragged => 6.0,
    };
    slider::Style {
        rail: slider::Rail {
            backgrounds: (fill.into(), tint(0.14).into()),
            width: 4.0,
            border: border::rounded(4),
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle { radius },
            background: text_primary().into(),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
        },
    }
}

/// An on/off switch in the accent color.
pub fn switch(theme: &Theme, status: toggler::Status) -> toggler::Style {
    let mut style = toggler::default(theme, status);
    if let toggler::Status::Active { is_toggled: true }
    | toggler::Status::Hovered { is_toggled: true } = status
    {
        style.background = accent().into();
    }
    style
}

/// `content` with `label` beside it at `position` while the pointer rests on it.
pub fn tip<'a, Message: 'a>(
    content: impl Into<iced::Element<'a, Message>>,
    label: impl text::IntoFragment<'a>,
    position: tooltip::Position,
) -> iced::Element<'a, Message> {
    let label = container(text(label).size(12))
        .padding([3, 8])
        .style(|_| panel(hero()).border(border::rounded(6)));
    tooltip(content, label, position).gap(4).into()
}

/// A thin vertical scrollbar with its own room beside the content, for narrow columns where
/// one drawn over the content would cover it.
pub fn side_scrollbar() -> scrollable::Direction {
    scrollable::Direction::Vertical(
        scrollable::Scrollbar::new()
            .width(4)
            .scroller_width(4)
            .spacing(4),
    )
}

/// The size of a section's heading inside a screen (a shelf of the home screen, a row of
/// search results or of an artist's page), of a side panel's, and of a dialog's.
pub const SECTION_SIZE: f32 = 20.0;

/// A bold heading of `size`.
pub fn heading<'a>(label: impl text::IntoFragment<'a>, size: f32) -> iced::widget::Text<'a> {
    text(label).size(size).font(BOLD)
}

/// The color of what went wrong: a soft red of its own, so an error never looks like the
/// accent the user picked (which may be red too, or green).
pub fn danger() -> Color {
    Color::from_rgb8(0xF2, 0x8B, 0x82)
}

/// What went wrong, the same size and color everywhere.
pub fn error<'a>(message: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(message).size(13).color(danger())
}

/// A quiet line of explanation, in the secondary color.
pub fn note<'a>(message: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(message).color(text_secondary())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_on_a_light_accent_is_dark() {
        assert_eq!(
            text_on(Color::from_rgb8(0xff, 0x44, 0x59)),
            Color::WHITE,
            "Encore's red"
        );
        assert_eq!(
            text_on(Color::from_rgb8(0x4d, 0x8d, 0xff)),
            Color::WHITE,
            "blue"
        );
        assert_ne!(
            text_on(Color::from_rgb8(0xf5, 0xc2, 0x42)),
            Color::WHITE,
            "yellow"
        );
        assert_ne!(
            text_on(Color::from_rgb8(0x88, 0xc0, 0xd0)),
            Color::WHITE,
            "Nord's blue"
        );
    }
}
