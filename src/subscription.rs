//! What the app listens to: `App::subscription`.

use std::time::Duration;

use iced::{Subscription, time, window};

use crate::{App, Message, discord, media_keys, together};

impl App {
    /// The timers and listeners `wants` asks for, as iced subscriptions: the clock while
    /// playing, animation frames while something moves, window resizes, the keyboard, the
    /// mouse's side buttons, the media keys, Discord and Listen Together.
    pub(crate) fn subscription(&self) -> Subscription<Message> {
        let wants = self.wants();
        let escape = if wants.escape.is_some() {
            iced::keyboard::listen().filter_map(|event| match event {
                iced::keyboard::Event::KeyPressed {
                    key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                    ..
                } => Some(Message::Escape),
                _ => None,
            })
        } else {
            Subscription::none()
        };
        let together = match wants.together {
            Some(together::Link::Host(config)) => {
                Subscription::run_with(config, together::host::run).map(together::Event::Host)
            }
            Some(together::Link::Guest(config)) => {
                Subscription::run_with(config, together::guest::run).map(together::Event::Guest)
            }
            None => Subscription::none(),
        };
        let frames = match wants.frames.map(|rate| (rate, rate.interval())) {
            Some((_, Some(interval))) => time::every(interval).map(Message::Frame),
            Some((_, None)) => window::frames().map(Message::Frame),
            None => Subscription::none(),
        };
        let tick = if wants.tick {
            time::every(Duration::from_secs(1)).map(Message::Tick)
        } else {
            Subscription::none()
        };
        Subscription::batch([
            window::resize_events().map(|(_id, size)| Message::WindowResized(size.into())),
            iced::event::listen_with(focus_events),
            escape,
            iced::keyboard::listen().filter_map(crate::shortcuts::from_key),
            iced::event::listen_with(crate::shortcuts::from_mouse),
            Subscription::run(media_keys::events),
            Subscription::run(discord::events),
            together.map(Message::Together),
            frames,
            tick,
        ])
    }
}

/// The window getting or losing the keyboard's focus.
fn focus_events(
    event: iced::Event,
    _status: iced::event::Status,
    _window: window::Id,
) -> Option<Message> {
    match event {
        iced::Event::Window(window::Event::Focused) => Some(Message::WindowFocused(true)),
        iced::Event::Window(window::Event::Unfocused) => Some(Message::WindowFocused(false)),
        _ => None,
    }
}
