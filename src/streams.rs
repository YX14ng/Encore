//! A stream fed by a future through a channel, for the listen-together server and connection.

use futures::channel::mpsc;
use futures::stream::{self, Stream, StreamExt as _};

/// The items `f` sends to the sender it gets, while it runs.
pub fn channel<T>(size: usize, f: impl AsyncFnOnce(mpsc::Sender<T>)) -> impl Stream<Item = T> {
    let (sender, receiver) = mpsc::channel(size);
    let runner = stream::once(f(sender)).filter_map(|()| async { None });
    stream::select(receiver, runner)
}

#[cfg(test)]
mod tests {
    use futures::SinkExt as _;

    use super::*;

    #[test]
    fn yields_what_the_future_sends_then_ends() {
        let items = channel(2, async |mut sender: mpsc::Sender<u32>| {
            for n in 1..=3 {
                let _ = sender.send(n).await;
            }
        });
        let all: Vec<u32> = futures::executor::block_on(items.collect());
        assert_eq!(all, vec![1, 2, 3]);
    }
}
