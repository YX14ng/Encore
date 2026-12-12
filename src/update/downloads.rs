//! Downloads for offline listening: fetching a collection's whole song list before it
//! downloads, and moving the downloads to the folder chosen in the settings.

use std::path::PathBuf;

use crate::effect::Effect;
use rust_i18n::t;

use crate::offline::{self, Event, FolderStatus, Offline};
use crate::youtube::{self, Collection, Tile};
use crate::{App, Message, download};

impl App {
    pub(super) fn downloads_event(&mut self, event: Event) -> Effect {
        match event {
            Event::Download(collection) => return self.download_collection(collection),
            Event::ListReady(shown, whole) => {
                // The whole list, under the id and looks of the collection on screen.
                let mut collection = shown;
                if let Ok(whole) = whole
                    && whole.tracks.len() >= collection.tracks.len()
                {
                    collection.tracks = whole.tracks;
                }
                let task = self.offline.start(collection);
                return self.save_offline_covers(task);
            }
            Event::PickFolder => return pick_folder(),
            Event::FolderPicked(Some(folder)) => return self.move_downloads(Some(folder)),
            Event::FolderPicked(None) => {}
            Event::UseDefaultFolder => return self.move_downloads(None),
            Event::FolderMoved(folder, result) => self.downloads_moved(folder, result),
            Event::TrackDone(collection, song, result) => {
                let task = self.offline.track_done(&collection, &song, result);
                return self.save_offline_covers(task);
            }
            Event::AskToRemove(id) => self.offline.ask_to_remove(id),
            Event::Keep => self.offline.keep(),
            Event::Remove(id) => {
                self.offline.keep();
                return self.offline.remove(&id);
            }
            Event::Checked(id, Ok(fresh)) => self.offline.checked(&id, fresh.tracks),
            // Nothing is known; the button stays as it was.
            Event::Checked(_, Err(_)) => {}
            Event::Update(id) => {
                let task = self.offline.update(&id);
                return self.save_offline_covers(task);
            }
            Event::Open(id) => {
                if let Some(collection) = self.offline.get(&id).cloned() {
                    self.go_to(crate::Screen::Collection);
                    let check = self.check_download(&tile_of(&collection));
                    return Effect::batch([self.online.show_collection(collection), check]);
                }
            }
        }
        Effect::none()
    }
}

/// Asks the user for a folder to keep the downloads in.
pub(super) fn pick_folder() -> Effect {
    let title = t!("audio.download_folder").into_owned();
    Effect::perform(
        async move {
            rfd::AsyncFileDialog::new()
                .set_title(title)
                .pick_folder()
                .await
                .map(|folder| folder.path().to_path_buf())
        },
        |folder| Message::Downloads(Event::FolderPicked(folder)),
    )
}

/// The card that opens `collection`.
pub(super) fn tile_of(collection: &Collection) -> Tile {
    Tile {
        kind: collection.kind,
        id: collection.id.clone(),
        title: collection.title.clone(),
        subtitle: collection.subtitle.clone(),
        image_url: collection.image_url.clone(),
    }
}

impl App {
    /// Download pressed, or pressed again for the songs that failed: every page of a playlist
    /// is fetched first, so a long one downloads whole even when only its first songs had
    /// loaded on screen.
    pub(super) fn download_collection(&mut self, collection: Collection) -> Effect {
        // While the downloads move, a new one would write its list into the old folder.
        if !self.offline.can_download(&collection.id) || self.download_folder.moving {
            return Effect::none();
        }
        let Some(client) = self.online.client() else {
            let task = self.offline.start(collection);
            return self.save_offline_covers(task);
        };
        self.offline.prepare(&collection.id);
        let tile = tile_of(&collection);
        Effect::perform(youtube::open_whole(client, tile), move |whole| {
            Message::Downloads(Event::ListReady(collection.clone(), whole))
        })
    }

    /// A downloaded playlist was opened: its song list is fetched again to see whether it
    /// changed on YouTube Music, which turns its Download button into Update.
    pub(crate) fn check_download(&self, tile: &Tile) -> Effect {
        if !self.offline.wants_check(&tile.id, tile.kind) {
            return Effect::none();
        }
        let Some(client) = self.online.client() else {
            return Effect::none();
        };
        let id = tile.id.clone();
        Effect::perform(youtube::open_whole(client, tile.clone()), move |fresh| {
            Message::Downloads(Event::Checked(id.clone(), fresh))
        })
    }

    /// Moves the downloads to `folder` (`None` is Encore's own), then keeps them there.
    pub(super) fn move_downloads(&mut self, folder: Option<PathBuf>) -> Effect {
        if self.download_folder.moving {
            return Effect::none();
        }
        if self.offline.is_busy() {
            self.download_folder.error = Some(t!("audio.download_folder_busy").into_owned());
            return Effect::none();
        }
        let from = download::offline_dir();
        let to = folder.clone().unwrap_or_else(download::default_offline_dir);
        if to == from {
            self.download_folder.error = None;
            self.keep_downloads_in(folder);
            return Effect::none();
        }
        self.download_folder = FolderStatus {
            moving: true,
            error: None,
        };
        Effect::perform(offline::move_downloads(from, to), move |result| {
            Message::Downloads(Event::FolderMoved(folder.clone(), result))
        })
    }

    /// The downloads finished moving to `folder`, or could not.
    pub(super) fn downloads_moved(&mut self, folder: Option<PathBuf>, result: Result<(), String>) {
        self.download_folder.moving = false;
        match result {
            Ok(()) => {
                self.keep_downloads_in(folder);
                self.offline = Offline::load();
            }
            Err(error) => self.download_folder.error = Some(error),
        }
    }

    fn keep_downloads_in(&mut self, folder: Option<PathBuf>) {
        download::set_offline_folder(folder.clone());
        self.sound.settings.download_folder = folder;
        self.sound.settings.save();
    }
}
