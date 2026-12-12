//! Going from screen to screen: what Back goes back to, and what Forward goes forward to after
//! going back, as in a browser.

use crate::effect::Effect;

use crate::library::Shelf;
use crate::sidebar::NavItem;
use crate::{App, Screen, search, youtube};

/// How many screens Back (and Forward) remember.
const HISTORY_LIMIT: usize = 30;

/// A screen, with the collection it showed if it was one.
pub(crate) type Place = (Screen, Option<Shown>);

/// The collection a collection screen showed.
#[derive(Debug, Clone)]
pub(crate) enum Shown {
    /// It had loaded: it shows again as it was, scrolled this many pixels down.
    Loaded(youtube::Collection, f32),
    /// It was left before it loaded (or it failed to): it opens again from its card.
    Opening(youtube::Tile),
}

impl App {
    /// Shows `screen`, remembering the one shown now (and its collection) for Back. Going
    /// somewhere new forgets what Forward led to.
    pub(crate) fn go_to(&mut self, screen: Screen) {
        // Another tab of the settings or another search is the same place; another collection
        // is a new one.
        let same_place = std::mem::discriminant(&screen) == std::mem::discriminant(&self.screen)
            && screen != Screen::Collection;
        if !same_place {
            let here = self.here();
            remember(&mut self.nav.back, here);
            self.nav.forward.clear();
        }
        self.screen = screen;
        self.follow_in_sidebar();
        // Going somewhere else is leaving the search box, and a question on the screen left.
        self.online.dismiss_suggestions();
        self.offline.keep();
    }

    /// Back: the screen shown before, or Home; the screen left is kept for Forward.
    pub(crate) fn go_back(&mut self) -> Effect {
        let place = match self.nav.back.pop() {
            Some(place) => place,
            None if self.screen == Screen::Home => return Effect::none(),
            None => (Screen::Home, None),
        };
        let here = self.here();
        remember(&mut self.nav.forward, here);
        self.show_place(place)
    }

    /// Forward: the screen Back left, if Back was used since the last new screen.
    pub(crate) fn go_forward(&mut self) -> Effect {
        let Some(place) = self.nav.forward.pop() else {
            return Effect::none();
        };
        let here = self.here();
        remember(&mut self.nav.back, here);
        self.show_place(place)
    }

    /// Whether Forward has somewhere to go.
    pub(crate) fn can_go_forward(&self) -> bool {
        !self.nav.forward.is_empty()
    }

    /// Forgets both ways, when a sidebar entry starts over from its screen.
    pub(crate) fn forget_places(&mut self) {
        self.nav.back.clear();
        self.nav.forward.clear();
    }

    /// The screen shown now, with its collection: the one loaded, or the card of the one
    /// still loading.
    fn here(&self) -> Place {
        if self.screen != Screen::Collection {
            return (self.screen, None);
        }
        let (shown, status, _) = self.online.collection();
        let collection = match (shown, status) {
            (Some(collection), search::Status::Done) => Some(Shown::Loaded(
                collection.clone(),
                self.collection_scroll.offset,
            )),
            _ => self.online.opened_from().cloned().map(Shown::Opening),
        };
        (self.screen, collection)
    }

    fn show_place(&mut self, (screen, collection): Place) -> Effect {
        self.screen = screen;
        self.follow_in_sidebar();
        self.online.dismiss_suggestions();
        match collection {
            Some(Shown::Loaded(collection, offset)) => {
                let shown = self.online.show_collection_in_place(collection);
                self.collection_scroll.offset = offset;
                let covers = self.fetch_covers_in_sight();
                let scrolled = Effect::ScrollTo(crate::effect::ScrollId::Collection, offset);
                Effect::batch([shown, scrolled, covers])
            }
            Some(Shown::Opening(tile)) => {
                let check = self.check_download(&tile);
                Effect::batch([self.online.open(tile), check])
            }
            None => Effect::none(),
        }
    }
}

impl App {
    /// Highlights the sidebar entry of the screen shown, when it has one; other screens keep
    /// the entry they were reached from, unhighlighted.
    fn follow_in_sidebar(&mut self) {
        let item = match self.screen {
            Screen::Home => NavItem::Home,
            Screen::Explore => NavItem::Explore,
            Screen::Account => NavItem::Account,
            Screen::Library(shelf) => match shelf {
                Shelf::History => NavItem::History,
                Shelf::Songs => NavItem::Songs,
                Shelf::Liked => NavItem::LikedMusic,
                Shelf::Albums => NavItem::Albums,
                Shelf::Artists => NavItem::Artists,
                Shelf::Subscriptions => NavItem::Subscriptions,
                Shelf::Podcasts => NavItem::Podcasts,
                Shelf::Mixes => NavItem::Radio,
                Shelf::Downloads => NavItem::Downloads,
            },
            _ => return,
        };
        self.sidebar.selected = item;
    }
}

fn remember(places: &mut Vec<Place>, place: Place) {
    if places.len() == HISTORY_LIMIT {
        places.remove(0);
    }
    places.push(place);
}

/// Where Back and Forward go.
#[derive(Debug, Default)]
pub(crate) struct Nav {
    /// The screens Back goes to, the latest last, with the collection each one showed.
    pub back: Vec<Place>,
    /// The screens Back left, for Forward.
    pub forward: Vec<Place>,
}

#[cfg(test)]
mod tests {
    use crate::settings_view::Tab;
    use crate::{App, Screen};

    /// Where `effect` scrolls the collection's list to, if anywhere.
    fn scrolled_to(effect: &crate::effect::Effect) -> Option<f32> {
        use crate::effect::{Effect, ScrollId};
        match effect {
            Effect::ScrollTo(ScrollId::Collection, offset) => Some(*offset),
            Effect::Batch(effects) => effects.iter().find_map(scrolled_to),
            _ => None,
        }
    }

    #[test]
    fn back_returns_to_where_a_collection_was_scrolled() {
        use crate::youtube::{Collection, TileKind};

        let mut app = App::new();
        let album = Collection {
            id: "album".to_string(),
            kind: TileKind::Album,
            title: "Album".to_string(),
            subtitle: String::new(),
            image_url: None,
            tracks: Vec::new(),
            artist: None,
        };
        let _ = app.online.show_collection(album);
        app.go_to(Screen::Collection);
        app.collection_scroll.offset = 1200.0;

        app.go_to(Screen::Search);
        app.collection_scroll.offset = 0.0;
        let back = app.go_back();
        assert_eq!(app.screen, Screen::Collection);
        assert_eq!(scrolled_to(&back), Some(1200.0));
        assert_eq!(app.collection_scroll.offset, 1200.0);
    }

    #[test]
    fn forward_goes_back_to_where_back_left() {
        let mut app = App::new();
        app.go_to(Screen::Search);
        app.go_to(Screen::Settings(Tab::Audio));
        assert!(!app.can_go_forward());

        let _ = app.go_back();
        assert_eq!(app.screen, Screen::Search);
        assert!(app.can_go_forward());
        let _ = app.go_forward();
        assert_eq!(app.screen, Screen::Settings(Tab::Audio));
        assert!(!app.can_go_forward());

        let _ = app.go_back();
        app.go_to(Screen::Together);
        assert!(
            !app.can_go_forward(),
            "a new screen forgets the way forward"
        );
    }

    #[test]
    fn back_remembers_every_screen_and_the_sidebar_follows() {
        use crate::Message;
        use crate::library::Shelf;
        use crate::sidebar::NavItem;

        let mut app = App::new();
        app.go_to(Screen::Library(Shelf::Songs));
        assert_eq!(app.sidebar.selected, NavItem::Songs);
        let _ = app.handle(Message::OpenSettings(Tab::Audio));
        let _ = app.handle(Message::OpenSettings(Tab::Appearance));
        let _ = app.handle(Message::Back);
        assert_eq!(
            app.screen,
            Screen::Library(Shelf::Songs),
            "another settings tab is not another screen to go back through"
        );
        let _ = app.handle(Message::Back);
        assert_eq!(app.screen, Screen::Home);
        assert_eq!(app.sidebar.selected, NavItem::Home);
    }

    #[test]
    fn back_with_no_history_goes_home_and_forward_returns() {
        let mut app = App::new();
        app.screen = Screen::Settings(Tab::Audio);
        let _ = app.go_back();
        assert_eq!(app.screen, Screen::Home);
        assert_eq!(app.sidebar.selected, crate::sidebar::NavItem::Home);
        let _ = app.go_forward();
        assert_eq!(app.screen, Screen::Settings(Tab::Audio));
        let _ = app.go_back();
        assert!(app.go_back().units() == 0, "Home with no history stays");
        assert_eq!(app.screen, Screen::Home);
    }

    #[test]
    fn a_collection_left_while_loading_opens_again() {
        use crate::Message;
        use crate::youtube::{Collection, Tile, TileKind};

        let tile = |id: &str| Tile {
            kind: TileKind::Album,
            id: id.to_string(),
            title: id.to_string(),
            subtitle: String::new(),
            image_url: None,
        };
        let mut app = App::new();
        let _ = app.handle(Message::OpenTile(tile("first")));
        let first = Collection {
            id: "first".to_string(),
            kind: TileKind::Album,
            title: "first".to_string(),
            subtitle: String::new(),
            image_url: None,
            tracks: Vec::new(),
            artist: None,
        };
        let _ = app.handle(Message::CollectionLoaded(
            "first".to_string(),
            Ok(crate::youtube::Opened {
                collection: first,
                more: None,
            }),
        ));
        let _ = app.handle(Message::OpenTile(tile("second")));
        // Back to the first one, which had loaded, before the second one came.
        let _ = app.handle(Message::Back);
        assert_eq!(
            app.online.collection().0.map(|c| c.id.as_str()),
            Some("first")
        );
        let _ = app.handle(Message::Forward);
        assert_eq!(app.screen, Screen::Collection);
        assert_eq!(*app.online.collection().1, crate::search::Status::Loading);
        assert!(app.online.take_opening("second"), "it is asked for again");
    }
}
