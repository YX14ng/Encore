//! What happens with the downloads, as messages to the app.

use std::path::PathBuf;

use crate::youtube::Collection;

/// A step of a download, or something the user did with the downloads.
#[derive(Debug, Clone)]
pub enum Event {
    /// Download button on a collection.
    Download(Collection),
    /// The whole song list of the collection on screen came (or did not), for its download.
    ListReady(Collection, Result<Collection, String>),
    /// Song `.1` of the download of collection `.0` finished, with its file, or failed.
    TrackDone(String, String, Result<PathBuf, String>),
    /// Settings: choose the folder the downloads are kept in.
    PickFolder,
    /// The folder chosen, if one was.
    FolderPicked(Option<PathBuf>),
    /// Settings: keep the downloads in Encore's own folder again.
    UseDefaultFolder,
    /// The downloads were moved to the folder (`None`: the default one), or could not be.
    FolderMoved(Option<PathBuf>, Result<(), String>),
    /// The button of a downloaded collection: asks whether to remove it.
    AskToRemove(String),
    /// Removes a downloaded collection, or stops and removes one downloading.
    Remove(String),
    /// Keeps the downloaded collection that asked whether to remove it.
    Keep,
    /// The song list of a downloaded playlist as YouTube Music has it now.
    Checked(String, Result<Collection, String>),
    /// Update button on a downloaded playlist that changed.
    Update(String),
    /// Opens a downloaded collection from the downloads shelf.
    Open(String),
}
