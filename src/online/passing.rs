//! Passing over the songs the user disliked, when they come up in the queue: which ones were
//! passed over since a song last played, so that a queue that only leads back to them stops,
//! and the disliked song that was left on because nothing came after it.

use super::Online;

impl Online {
    /// Notes that song `id`, disliked, is passed over. `false` if it already was since a song
    /// last played: the queue only leads back to such songs, and going on would never end.
    pub fn pass_over(&mut self, id: &str) -> bool {
        self.passed_over.insert(id.to_string())
    }

    /// A song plays (or the queue stops): the count of songs passed over starts again.
    pub fn nothing_passed_over(&mut self) {
        self.passed_over.clear();
    }

    /// Moves to song `index` as if it had just started, for tests of what happens then.
    #[cfg(test)]
    pub fn start_at(&mut self, index: usize) {
        self.queue.set_playing(index);
    }

    /// Stops on the song playing, which was to be passed over but has nothing after it. It
    /// waits paused; if autoplay then brings songs, the first of them plays in its place.
    pub fn wait_for_more(&mut self) {
        self.set_paused(true);
        self.waits_for_more = true;
    }
}
