//! Every sentence the desk shows.
pub(crate) const DESK: &str = "Inbox";
pub(crate) const SAVED_MESSAGES: &str = "Saved messages";
pub(crate) const SAVED_ACTIONS: &str = "Saved message actions";
pub(crate) const LOADING_SAVED: &str = "Reading what you saved";
pub(crate) const NOTHING_SAVED: &str = "Nothing saved";
pub(crate) const NOTHING_SAVED_DETAIL: &str =
    "Save a message from its menu in any room, and it waits for you here.";
pub(crate) const WHAT_YOU_SAVED: &str = "what you saved";
pub(crate) const REMOVED: &str = "Removed from Saved";
pub(crate) const UNDO: &str = "Undo";
pub(crate) const REMOVE_FROM_SAVED: &str = "Remove from saved";
pub(crate) const COPY_LINK: &str = "Copy link";
pub(crate) const LINK_COPIED: &str = "Link copied";
pub(crate) const DELETED: &str = "This message was deleted.";
pub(crate) const AGENT: &str = "Agent";

pub(crate) fn saved_ago(now: u64, then: u64) -> String {
    saved(&view::design::ago(now, then))
}

fn saved(ago: &str) -> String {
    format!("Saved {ago}")
}

pub(crate) fn saved_label(
    author: &str,
    place: &str,
    said: &str,
    file: Option<&str>,
    ago: &str,
) -> String {
    let said = (!said.is_empty()).then(|| said.to_owned());
    let file = file.map(|name| format!("File {name}"));
    let said = said.into_iter().chain(file).collect::<Vec<_>>().join(", ");
    format!("{author} in {place}: {said}, {}", saved(ago))
}

pub(crate) fn open_in(place: &str) -> String {
    format!("Open in {place}")
}

pub(crate) fn not_saved(said: &str) -> String {
    format!("Saved didn't change: {said}")
}
