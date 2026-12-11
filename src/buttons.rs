//! The round buttons every screen shares: the accented one for the main action, the outlined
//! one beside it, and the chips that pick one of a few options. A button without a message is
//! drawn faded and does nothing.

use iced::widget::{button, text};
use iced::{Color, Element, border};

use crate::theme;

/// The padding of the accented and outlined buttons.
const PADDING: [u16; 2] = [8, 20];
/// The padding of chips, and of the buttons of a compact bar.
pub const COMPACT_PADDING: [u16; 2] = [6, 14];
/// How much a disabled button fades.
const DISABLED_ALPHA: f32 = 0.45;

/// The button for the main action of a screen or dialog.
pub fn accent<'a, Message: Clone + 'a>(
    label: impl text::IntoFragment<'a>,
    message: impl Into<Option<Message>>,
) -> Element<'a, Message> {
    button(text(label).size(14))
        .on_press_maybe(message.into())
        .padding(PADDING)
        .style(|_, status| accent_style(status))
        .into()
}

/// A quieter button beside the accented one.
pub fn outlined<'a, Message: Clone + 'a>(
    label: impl text::IntoFragment<'a>,
    message: impl Into<Option<Message>>,
) -> Element<'a, Message> {
    button(text(label).size(14))
        .on_press_maybe(message.into())
        .padding(PADDING)
        .style(|_, status| outlined_style(status))
        .into()
}

/// One of a few options side by side, accented while `selected`.
pub fn chip<'a, Message: Clone + 'a>(
    label: impl text::IntoFragment<'a>,
    selected: bool,
    message: Message,
) -> Element<'a, Message> {
    button(text(label).size(13))
        .on_press(message)
        .padding(COMPACT_PADDING)
        .style(move |_, status| chip_style(status, selected))
        .into()
}

/// The accented look: the accent color, a little lighter under the pointer.
pub fn accent_style(status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered => theme::accent().scale_alpha(0.85),
        button::Status::Disabled => theme::accent().scale_alpha(DISABLED_ALPHA),
        _ => theme::accent(),
    };
    button::Style {
        background: Some(background.into()),
        text_color: faded(theme::on_accent(), status),
        border: border::rounded(18),
        ..button::Style::default()
    }
}

/// The outlined look: clear with a thin line, tinted under the pointer.
pub fn outlined_style(status: button::Status) -> button::Style {
    let mut style = theme::flat_button(status, false);
    style.text_color = faded(theme::text_primary(), status);
    style.border = border::rounded(18).color(theme::line()).width(1);
    style
}

fn chip_style(status: button::Status, selected: bool) -> button::Style {
    if selected {
        return button::Style {
            border: border::rounded(16),
            ..accent_style(status)
        };
    }
    let mut style = outlined_style(status);
    style.border = border::rounded(16).color(theme::line()).width(1);
    style
}

fn faded(color: Color, status: button::Status) -> Color {
    if status == button::Status::Disabled {
        color.scale_alpha(DISABLED_ALPHA)
    } else {
        color
    }
}
