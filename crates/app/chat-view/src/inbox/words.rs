//! Every sentence the desk shows.
use view::Words;

pub(crate) const DESK: Words = crate::sentences::inbox;
pub(crate) const SAVED_MESSAGES: Words = crate::sentences::saved_messages;
pub(crate) const SAVED_ACTIONS: Words = crate::sentences::saved_message_actions;
pub(crate) const LOADING_SAVED: Words = crate::sentences::reading_what_you_saved;
pub(crate) const NOTHING_SAVED: Words = crate::sentences::nothing_saved;
pub(crate) const NOTHING_SAVED_DETAIL: Words = crate::sentences::save_message_from_its_menu;
pub(crate) const WHAT_YOU_SAVED: Words = crate::sentences::what_you_saved;
pub(crate) const REMOVED: Words = crate::sentences::removed_from_saved;
pub(crate) const UNDO: Words = crate::sentences::undo;
pub(crate) const REMOVE_FROM_SAVED: Words = crate::sentences::remove_from_saved;
pub(crate) const COPY_LINK: Words = crate::sentences::copy_link;
pub(crate) const LINK_COPIED: Words = crate::sentences::link_copied;
pub(crate) const DELETED: Words = crate::sentences::this_message_was_deleted;
pub(crate) const AGENT: Words = crate::sentences::agent;

pub(crate) fn saved_ago(now: u64, then: u64) -> String {
    saved(&view::design::ago(now, then))
}

fn saved(ago: &str) -> String {
    say!(saved_ago, ago)
}

pub(crate) fn saved_label(author: &str, place: &str, ago: &str) -> String {
    say!(author_in_place_ago, author, place, ago = saved(ago))
}

pub(crate) fn saved_words(said: &str, file: Option<&str>) -> String {
    let file = file.map(|name| say!(file_name, name));
    view::design::heard([said.to_owned(), file.unwrap_or_default()])
}

pub(crate) fn open_in(place: &str) -> String {
    say!(open_in_place, place)
}

pub(crate) fn not_saved(said: &str) -> String {
    say!(saved_didnt_change_why, why = said)
}
