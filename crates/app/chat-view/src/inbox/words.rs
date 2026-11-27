//! Every sentence the desk shows.
pub(crate) const DESK: &str = "Inbox";
pub(crate) const SAVED_MESSAGES: &str = "Saved messages";
pub(crate) const SAVED_ACTIONS: &str = "Saved message actions";
pub(crate) const LOADING_SAVED: &str = "Loading what you saved…";
pub(crate) const NOTHING_SAVED: &str = "Nothing saved";
pub(crate) const NOTHING_SAVED_DETAIL: &str =
    "Save a message from its menu in any room, and it waits for you here.";
pub(crate) const REMOVED: &str = "Removed from Saved";
pub(crate) const UNDO: &str = "Undo";
pub(crate) const REMOVE_FROM_SAVED: &str = "Remove from saved";
pub(crate) const COPY_LINK: &str = "Copy link";
pub(crate) const DELETED: &str = "This message was deleted.";
pub(crate) const AGENT: &str = "Agent";

pub(crate) fn saved_ago(ago: &str) -> String {
    format!("Saved {ago}")
}

pub(crate) fn saved_label(author: &str, place: &str) -> String {
    format!("{author} in {place}")
}

pub(crate) fn open_in(place: &str) -> String {
    format!("Open in {place}")
}

pub(crate) fn not_saved(said: &str) -> String {
    format!("Saved didn't change: {said}")
}

pub(crate) fn account(number: u64) -> String {
    format!("account {number}")
}
