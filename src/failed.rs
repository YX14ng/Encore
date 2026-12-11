//! What a screen shows when its content could not load: why, and a way to try again.

use iced::Element;
use iced::widget::{column, text};
use rust_i18n::t;

use crate::{Message, theme};

/// `error`, in the color errors have everywhere, and a Try again button that sends `retry`.
pub fn view<'a>(
    error: impl text::IntoFragment<'a>,
    retry: Option<Message>,
) -> Element<'a, Message> {
    column![text(error).size(14).color(theme::accent())]
        .push(retry.map(|retry| crate::buttons::outlined(t!("failed.try_again"), retry)))
        .spacing(12)
        .into()
}
