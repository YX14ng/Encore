//! Removing a finished download asks first: its button turns into "Remove download" and
//! "Keep", since the files take long to download again.

use super::Offline;

impl Offline {
    /// The downloaded collection `id`'s button was pressed: it asks whether to remove it.
    pub fn ask_to_remove(&mut self, id: String) {
        self.asking = Some(id);
    }

    /// Nothing is removed: the question goes away.
    pub fn keep(&mut self) {
        self.asking = None;
    }

    /// Whether the download of collection `id` asks whether to remove it.
    pub fn is_asking(&self, id: &str) -> bool {
        self.asking.as_deref() == Some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::super::State;
    use super::super::tests::{collection, offline_with};

    #[test]
    fn a_finished_download_is_removed_only_once_the_user_says_so() {
        let mut offline = offline_with(vec![collection("a", &["s1"])]);
        offline.ask_to_remove("a".to_string());
        assert!(offline.is_asking("a"));
        assert_eq!(offline.state("a"), State::Downloaded, "nothing is gone yet");
        offline.keep();
        assert!(!offline.is_asking("a"));
        assert_eq!(offline.state("a"), State::Downloaded);
    }
}
