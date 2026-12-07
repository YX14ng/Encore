//! The Last.fm part of the account screen: the API account fields when there is none yet, then
//! connecting, who is scrobbling and the listens waiting to be sent.

use iced::font::Weight;
use iced::widget::{button, column, row, text, text_input};
use iced::{Element, Font, border};
use rust_i18n::t;

use super::{Event, LastFm, Status};
use crate::{Message, library, theme};

impl LastFm {
    /// The Last.fm part of the account screen.
    pub fn view(&self) -> Element<'_, Message> {
        let title = text("Last.fm").size(20).font(Font {
            weight: Weight::Bold,
            ..theme::INTER
        });
        let mut content = column![title].spacing(14).padding([8, 32]).max_width(720);

        content = match &self.status {
            Status::NeedsKeys => content.push(self.key_form()),
            Status::SignedOut => content
                .push(library::note(t!("scrobbler.connect_note")))
                .push(library::accent_button(
                    t!("scrobbler.connect"),
                    Message::LastFm(Event::Connect),
                )),
            Status::Connecting => content.push(library::note(t!("scrobbler.approve"))),
            Status::Connected(session) => content
                .push(library::note(t!(
                    "scrobbler.scrobbling_as",
                    name = session.name
                )))
                .push(library::accent_button(
                    t!("scrobbler.disconnect"),
                    Message::LastFm(Event::Disconnect),
                )),
            Status::Failed(error) => content
                .push(text(t!("scrobbler.connect_failed", error = error)).color(theme::accent()))
                .push(library::accent_button(
                    t!("scrobbler.connect"),
                    Message::LastFm(Event::Connect),
                )),
        };
        // An account from the environment is changed there, not here.
        if !matches!(self.status, Status::NeedsKeys | Status::Connecting) && !self.keys_in_env {
            content = content.push(secondary(
                t!("scrobbler.forget_keys"),
                Message::LastFm(Event::ForgetKeys),
            ));
        }

        if !self.pending.is_empty() {
            content = content.push(library::note(match self.pending.len() {
                1 => t!("scrobbler.pending_one"),
                count => t!("scrobbler.pending_many", count = count),
            }));
        }
        if let Some(error) = &self.last_error {
            content = content.push(text(error).size(13).color(theme::text_secondary()));
        }
        content.into()
    }

    /// Asks for the user's own API account: a button to Last.fm's page that makes one, and the
    /// two values it shows.
    fn key_form(&self) -> Element<'_, Message> {
        let field = |label, value, on_input: fn(String) -> Event| {
            text_input(label, value)
                .on_input(move |text| Message::LastFm(on_input(text)))
                .on_submit(Message::LastFm(Event::SaveKeys))
                .padding([8, 12])
                .size(14)
        };
        let mut form = column![
            library::note(t!("scrobbler.keys_note")),
            secondary(
                t!("scrobbler.create_account"),
                Message::LastFm(Event::OpenApiPage)
            ),
            column![
                text(t!("scrobbler.api_key")).size(13),
                field(
                    &t!("scrobbler.api_key"),
                    &self.form.api_key,
                    Event::KeyTyped
                ),
            ]
            .spacing(6),
            column![
                text(t!("scrobbler.shared_secret")).size(13),
                field(
                    &t!("scrobbler.shared_secret"),
                    &self.form.secret,
                    Event::SecretTyped
                )
                .secure(true),
            ]
            .spacing(6),
        ]
        .spacing(14);
        if let Some(error) = &self.form.error {
            form = form.push(text(error).size(13).color(theme::accent()));
        }
        form.push(row![library::accent_button(
            t!("scrobbler.save_keys"),
            Message::LastFm(Event::SaveKeys)
        )])
        .into()
    }
}

/// An outlined button, quieter than the accented one.
fn secondary<'a>(label: impl text::IntoFragment<'a>, message: Message) -> Element<'a, Message> {
    button(text(label).size(14))
        .on_press(message)
        .padding([8, 18])
        .style(|_, status| {
            let mut style = theme::flat_button(status, false);
            style.border = border::rounded(18).color(theme::line()).width(1);
            style
        })
        .into()
}
