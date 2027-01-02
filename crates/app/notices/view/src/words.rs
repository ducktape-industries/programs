//! What the list says, in the reader's tongue.
use view::design;
use view::methods::{HeldNotice, Session};
use view::prelude::*;

pub(crate) const NAME: Words = crate::sentences::notifications;
pub(crate) const READ_ALL: Words = crate::sentences::mark_all_read;
pub(crate) const ALL_READ: Words = crate::sentences::all_read;
pub(crate) const CLEAR_READ: Words = crate::sentences::clear_read;
pub(crate) const CLEARED: Words = crate::sentences::read_notifications_cleared;
pub(crate) const LESS: Words = crate::sentences::show_less;
pub(crate) const SETTINGS: Words = crate::sentences::notification_settings;
pub(crate) const TODAY: Words = crate::sentences::today;
pub(crate) const EARLIER: Words = crate::sentences::earlier;
pub(crate) const NONE: Words = crate::sentences::no_new_notifications;
pub(crate) const HERE: Words = crate::sentences::i_will_be_here;
pub(crate) const ELSEWHERE: Words = crate::sentences::not_listed_here;

pub(crate) fn where_the_list_is_on(is_a_phone: bool) -> Words {
    match is_a_phone {
        true => crate::sentences::in_the_tab,
        false => crate::sentences::under_the_bell,
    }
}

pub(crate) fn unread(count: usize) -> String {
    say!(count_unread, count)
}

/// What a phone says under the name of the list: whose notices they are, and how many wait to be read
/// or that the network is out of reach.
pub(crate) fn caption(session: &Session, count: usize) -> String {
    let network = design::network_called(&session.chain_id);
    let stands = match (session.connected, count) {
        (false, _) => say!(reconnecting).to_owned(),
        (true, 0) => String::new(),
        (true, count) => unread(count),
    };
    let said = [network, &stands];
    let said = said.into_iter().filter(|part| !part.is_empty());
    said.collect::<Vec<_>>().join(" · ")
}

/// Which day of the reader's a time in milliseconds is on.
pub(crate) fn day(at: u64) -> u64 {
    design::local(at) / 86_400_000
}

/// How long before `now` a time was: `now`, `3m`, `4h` of the same day, `Yesterday`, `5d`.
pub(crate) fn age(now: u64, at: u64) -> String {
    let nights = day(now).saturating_sub(day(at));
    match (now.saturating_sub(at) / 60_000, nights) {
        (0, _) => say!(now).to_owned(),
        (1..60, _) | (_, 0) => design::ago(now, at),
        (_, 1) => say!(yesterday).to_owned(),
        (_, nights) => say!(nights_d, nights),
    }
}

/// [`age`] in a line of its own words: `5m ago`.
pub(crate) fn ago(now: u64, at: u64) -> String {
    let age = age(now, at);
    let nights = day(now).saturating_sub(day(at));
    match (now.saturating_sub(at) / 60_000, nights) {
        (0, _) => age,
        (60.., 1) => say!(yesterday_in_text).to_owned(),
        _ => say!(age_ago, age),
    }
}

/// What the line under the one said of a thing's notices says, which shows the `more` others.
pub(crate) fn more(more: usize) -> String {
    say!(count_more, more)
}

pub(crate) fn more_heard(more: usize, thing: &str) -> String {
    say!(count_more_in_thing, more, thing)
}

pub(crate) fn less_heard(thing: &str) -> String {
    say!(show_less_in_thing, thing)
}

/// A notice's title as a screen reader says it, `is_read` with all its line stands for.
pub(crate) fn heard(notice: &HeldNotice, is_read: bool) -> String {
    let title = &notice.title;
    match is_read {
        true => title.clone(),
        false => say!(unread_title, title),
    }
}

pub(crate) fn stands_for(count: u32) -> Option<String> {
    (count > 1).then(|| say!(count_notifications, count))
}
