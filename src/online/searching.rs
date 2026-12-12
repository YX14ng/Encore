//! The search box and its suggestions, searching, and the results screen.

use crate::effect::Effect;
use rust_i18n::t;

use crate::Message;
use crate::search::{Filter, Results, Status};
use crate::youtube::{self, SearchPage, TopResult};

use super::Online;

impl Online {
    /// Updates the query and asks YouTube Music for suggestions.
    pub fn query_changed(&mut self, query: String) -> Effect {
        self.query = query;
        let request = self.suggestions.typed(&self.query);
        let typed = self.query.trim().to_string();
        let Some(client) = self.client.clone().filter(|_| !typed.is_empty()) else {
            self.suggestions.clear();
            return Effect::none();
        };
        Effect::perform(youtube::suggestions(client, typed), move |result| {
            Message::SuggestionsLoaded(request, result)
        })
    }

    /// Shows suggestions, unless the text changed since they were asked for.
    pub fn suggestions_loaded(&mut self, request: u64, result: Result<Vec<String>, String>) {
        self.suggestions.loaded(request, result.unwrap_or_default());
    }

    /// The suggestions under the search box.
    pub fn suggestions(&self) -> &[String] {
        self.suggestions.terms()
    }

    /// The suggestion picked with the arrows, if any.
    pub fn highlighted_suggestion(&self) -> Option<usize> {
        self.suggestions.highlighted()
    }

    /// ↑ or ↓ while suggestions show: picks the next one, putting it in the search box.
    /// Returns `false` with no suggestions, so the arrow does what it does elsewhere.
    pub fn step_suggestion(&mut self, step: i32) -> bool {
        match self.suggestions.step(step) {
            Some(shown) => {
                self.query = shown;
                true
            }
            None => false,
        }
    }

    /// The number of the latest request for suggestions, for tests to answer it.
    #[cfg(test)]
    pub fn suggestion_request(&self) -> u64 {
        self.suggestions.request()
    }

    /// Whether suggestions show under the search box.
    pub fn has_suggestions(&self) -> bool {
        !self.suggestions.terms().is_empty()
    }

    /// Takes the suggestions away: the user went elsewhere, or pressed Escape.
    pub fn dismiss_suggestions(&mut self) {
        self.suggestions.clear();
    }

    /// Runs a search for the current query.
    pub fn search(&mut self) -> Effect {
        self.suggestions.clear();
        let query = self.query.trim().to_string();
        if query.is_empty() {
            return Effect::none();
        }
        let Some(client) = self.client.clone() else {
            self.status = Status::Failed(t!("online.client_not_started").into_owned());
            return Effect::none();
        };
        self.status = Status::Loading;
        self.filter = Filter::All;
        self.page = SearchPage::default();
        self.searched = query.clone();
        self.searches += 1;
        let search = self.searches;
        Effect::perform(youtube::search_all(client, query), move |result| {
            Message::SearchFinished(search, result)
        })
    }

    /// Shows the results of search number `search` and starts downloading their images.
    pub fn search_finished(&mut self, search: u64, result: Result<SearchPage, String>) -> Effect {
        if search != self.searches {
            return Effect::none();
        }
        match result {
            Ok(page) => {
                self.status = Status::Done;
                self.page = page;
                let page = &self.page;
                let urls: Vec<String> = page
                    .top
                    .iter()
                    .filter_map(|top| match top {
                        TopResult::Track(track) => track.cover_url.clone(),
                        TopResult::Tile(tile) => tile.image_url.clone(),
                    })
                    .chain(
                        page.songs
                            .iter()
                            .chain(&page.videos)
                            .filter_map(|t| t.cover_url.clone()),
                    )
                    .chain(
                        page.albums
                            .iter()
                            .chain(&page.artists)
                            .chain(&page.playlists)
                            .filter_map(|tile| tile.image_url.clone()),
                    )
                    .collect();
                self.fetch_images(urls)
            }
            Err(error) => {
                self.status = Status::Failed(error);
                Effect::none()
            }
        }
    }

    /// Switches the chip filter.
    pub fn set_filter(&mut self, filter: Filter) {
        self.filter = filter;
    }

    /// What the results screen draws.
    pub fn results(&self) -> Results<'_> {
        Results {
            query: &self.searched,
            status: &self.status,
            page: &self.page,
            filter: self.filter,
            error: self.error.as_deref(),
            shared: self.shared(),
        }
    }
}
