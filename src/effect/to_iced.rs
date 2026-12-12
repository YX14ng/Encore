//! Runs effects with iced: futures become tasks, window operations go to the newest window.

use iced::advanced::widget::operation::{Focusable, Operation, Outcome};
use iced::advanced::widget::{Id, operate};
use iced::widget::operation::{AbsoluteOffset, RelativeOffset, scroll_to, snap_to};
use iced::{Rectangle, Task, window};

use super::{Effect, Focus, ScrollId, WindowOp};
use crate::Message;

/// The iced task that does what `effect` asks.
pub fn into_task(effect: Effect) -> Task<Message> {
    match effect {
        Effect::None => Task::none(),
        Effect::Batch(effects) => Task::batch(effects.into_iter().map(into_task)),
        Effect::Future(future) => Task::future(future).and_then(Task::done),
        Effect::Window(op) => window_task(op),
        Effect::CopyText(text) => iced::clipboard::write(text),
        Effect::ScrollToTop(list) => snap_to(scroll_id(list), RelativeOffset::START),
        Effect::ScrollTo(list, offset) => scroll_to(
            scroll_id(list),
            AbsoluteOffset {
                x: None,
                y: Some(offset),
            },
        ),
        Effect::Focus(Focus::Search) => iced::widget::operation::focus(crate::sidebar::SEARCH_ID),
        Effect::Focus(Focus::PlaylistName) => {
            iced::widget::operation::focus(crate::playlists::NAME_ID)
        }
        Effect::Focus(Focus::Next) => iced::widget::operation::focus_next(),
        Effect::Focus(Focus::Previous) => iced::widget::operation::focus_previous(),
        Effect::UnlessTyping(message) => operate(AnyFocused(false)).then(move |typing| {
            if typing {
                Task::none()
            } else {
                Task::done(*message.clone())
            }
        }),
    }
}

/// The widget id of a list the app scrolls.
fn scroll_id(list: ScrollId) -> &'static str {
    match list {
        ScrollId::Collection => crate::collection::SCROLL_ID,
        ScrollId::Shelf => crate::library::SHELF_SCROLL_ID,
    }
}

fn window_task(op: WindowOp) -> Task<Message> {
    match op {
        WindowOp::FullScreen(on) => {
            let mode = if on {
                window::Mode::Fullscreen
            } else {
                window::Mode::Windowed
            };
            window::latest().and_then(move |id| window::set_mode(id, mode))
        }
        WindowOp::MeasureForMini => window::latest()
            .and_then(|id| window::size(id).map(|size| Message::MiniEntered(size.into()))),
        WindowOp::Shrink(size) => window::latest().and_then(move |id| {
            Task::batch([
                // The mini player is smaller than the window may otherwise be.
                window::set_min_size(id, None),
                window::resize(id, size.into()),
                window::set_level(id, window::Level::AlwaysOnTop),
            ])
        }),
        WindowOp::Restore(size) => window::latest().and_then(move |id| {
            Task::batch([
                window::set_level(id, window::Level::Normal),
                window::resize(id, size.into()),
                window::set_min_size(id, Some(crate::layout::MIN_SIZE)),
            ])
        }),
        WindowOp::Quit => iced::exit(),
        WindowOp::AskMinimized => {
            window::latest().and_then(|id| window::is_minimized(id).map(Message::Minimized))
        }
        WindowOp::Raise => window::latest().and_then(|id| {
            Task::batch([
                window::minimize(id, false),
                window::gain_focus(id),
                window::request_user_attention(id, Some(window::UserAttention::Informational)),
            ])
        }),
        #[cfg(windows)]
        WindowOp::FindHandle => iced::window::oldest()
            .and_then(iced::window::raw_id::<Message>)
            .map(Message::MainWindowFound),
    }
}

/// Whether any widget has the focus, with an id or not.
struct AnyFocused(bool);

impl Operation<bool> for AnyFocused {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<bool>)) {
        operate(self);
    }

    fn focusable(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
        self.0 |= state.is_focused();
    }

    fn finish(&self) -> Outcome<bool> {
        Outcome::Some(self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Field(bool);

    impl Focusable for Field {
        fn is_focused(&self) -> bool {
            self.0
        }
        fn focus(&mut self) {}
        fn unfocus(&mut self) {}
    }

    #[test]
    fn a_focused_field_is_found_with_or_without_an_id() {
        let mut look = AnyFocused(false);
        look.focusable(None, Rectangle::default(), &mut Field(false));
        assert!(matches!(look.finish(), Outcome::Some(false)));
        look.focusable(None, Rectangle::default(), &mut Field(true));
        look.focusable(None, Rectangle::default(), &mut Field(false));
        assert!(matches!(look.finish(), Outcome::Some(true)));
    }
}
