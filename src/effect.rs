//! What the app asks for besides changing its state: work that ends in a message, and things
//! only the window can do. The logic returns an `Effect`; the front-end runs it (see
//! `to_iced`). Keeping it apart from the interface library lets the logic outlive a change of
//! that library.

mod to_iced;

use std::future::Future;

use futures::FutureExt as _;
use futures::future::BoxFuture;

use crate::Message;
use crate::geometry::Size;

pub use to_iced::into_task;

/// Something for the front-end to do.
pub enum Effect {
    None,
    Batch(Vec<Effect>),
    /// Work in the background; its answer, if any, goes back to the app.
    Future(BoxFuture<'static, Option<Message>>),
    Window(WindowOp),
    /// Puts text on the clipboard.
    CopyText(String),
    /// Scrolls a list back to its top.
    ScrollToTop(ScrollId),
    /// Scrolls a list to this many pixels from its top.
    ScrollTo(ScrollId, f32),
    /// Sends the message unless a text field has the focus.
    UnlessTyping(Box<Message>),
    /// Moves the keyboard focus.
    Focus(Focus),
}

/// Where the keyboard focus goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// The sidebar's search box.
    Search,
    /// The name field of the new playlist dialog.
    PlaylistName,
    /// The next text field, as Tab does in other apps.
    Next,
    /// The text field before.
    Previous,
}

/// What the window is asked to do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WindowOp {
    FullScreen(bool),
    /// Measures the window and answers `Message::MiniEntered` with its size.
    MeasureForMini,
    /// Shrinks the window to `size` and keeps it above the others.
    Shrink(Size),
    /// Gives the window back `size`, at the normal level.
    Restore(Size),
    /// Closes Encore (to restart into a new version).
    Quit,
    /// Asks whether the window is minimized, answered with `Message::Minimized`.
    AskMinimized,
    /// Brings the window in front of the others, as far as the desktop lets a window do so by
    /// itself; where it does not, the window asks for attention.
    Raise,
    /// Asks for the window's handle, which the Windows media controls need; answers
    /// `Message::MainWindowFound`.
    #[cfg(windows)]
    FindHandle,
}

/// The lists the app scrolls by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollId {
    /// The open collection's page.
    Collection,
    /// The library screen's list.
    Shelf,
}

impl Effect {
    pub fn none() -> Self {
        Self::None
    }

    /// Sends `message` back to the app.
    #[cfg(test)]
    pub fn done(message: Message) -> Self {
        Self::Future(futures::future::ready(Some(message)).boxed())
    }

    /// Runs `future` and turns its answer into a message.
    pub fn perform<T, F>(future: F, to_message: impl FnOnce(T) -> Message + Send + 'static) -> Self
    where
        F: Future<Output = T> + Send + 'static,
    {
        Self::Future(future.map(|answer| Some(to_message(answer))).boxed())
    }

    /// Runs `future` for what it does, not for an answer.
    pub fn discard<T>(future: impl Future<Output = T> + Send + 'static) -> Self {
        Self::Future(future.map(|_| None).boxed())
    }

    /// All of `effects`, flattened, without the empty ones.
    pub fn batch(effects: impl IntoIterator<Item = Effect>) -> Self {
        let mut all = Vec::new();
        for effect in effects {
            match effect {
                Self::None => {}
                Self::Batch(inner) => all.extend(inner),
                effect => all.push(effect),
            }
        }
        match all.len() {
            0 => Self::None,
            1 => all.pop().unwrap_or(Self::None),
            _ => Self::Batch(all),
        }
    }

    /// How many things the front-end will do: futures and operations.
    #[cfg(test)]
    pub fn units(&self) -> usize {
        match self {
            Self::None => 0,
            Self::Batch(effects) => effects.iter().map(Self::units).sum(),
            _ => 1,
        }
    }
}

impl std::fmt::Debug for Effect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::None => write!(f, "None"),
            Self::Batch(effects) => f.debug_tuple("Batch").field(effects).finish(),
            Self::Future(_) => write!(f, "Future"),
            Self::Window(op) => f.debug_tuple("Window").field(op).finish(),
            Self::CopyText(text) => f.debug_tuple("CopyText").field(text).finish(),
            Self::ScrollToTop(id) => f.debug_tuple("ScrollToTop").field(id).finish(),
            Self::ScrollTo(id, offset) => {
                f.debug_tuple("ScrollTo").field(id).field(offset).finish()
            }
            Self::UnlessTyping(message) => f.debug_tuple("UnlessTyping").field(message).finish(),
            Self::Focus(focus) => f.debug_tuple("Focus").field(focus).finish(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_flattens_and_drops_nones() {
        let effect = Effect::batch([
            Effect::none(),
            Effect::batch([Effect::done(Message::Next), Effect::none()]),
            Effect::done(Message::Previous),
        ]);
        assert_eq!(effect.units(), 2);
        assert!(matches!(effect, Effect::Batch(ref all) if all.len() == 2));
        assert!(matches!(Effect::batch([Effect::none()]), Effect::None));
        assert!(matches!(
            Effect::batch([Effect::done(Message::Next)]),
            Effect::Future(_)
        ));
    }

    #[test]
    fn perform_maps_the_answer() {
        let effect = Effect::perform(async { 2 }, |n| {
            if n == 2 {
                Message::Next
            } else {
                Message::Previous
            }
        });
        let Effect::Future(future) = effect else {
            panic!("a future");
        };
        let answer = futures::executor::block_on(future);
        assert!(matches!(answer, Some(Message::Next)));
    }

    #[test]
    fn discard_answers_nothing() {
        let Effect::Future(future) = Effect::discard(async { 7 }) else {
            panic!("a future");
        };
        assert!(futures::executor::block_on(future).is_none());
    }
}
