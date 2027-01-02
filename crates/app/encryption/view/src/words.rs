//! What the page says of a key that opens something, or that does not yet.
use encryption_contract::CopyState;

pub(crate) fn unread(what: &str, why: &str) -> String {
    format!("{what}: {why}")
}

pub(crate) fn yours(state: CopyState) -> &'static str {
    match state {
        CopyState::Opens => say!(your_devices_can_open_it),
        CopyState::NoKey => say!(your_devices_have_no_key),
        CopyState::NoCopy | CopyState::UnderEarlierKey => say!(your_devices_wait_for_its),
        CopyState::Failed => say!(your_devices_could_not_open),
    }
}

pub(crate) fn theirs(state: CopyState) -> &'static str {
    match state {
        CopyState::Opens => say!(can_open_it),
        CopyState::NoKey => say!(gets_key_after_opening_app),
        CopyState::NoCopy | CopyState::UnderEarlierKey => say!(waits_for_its_key_from),
        CopyState::Failed => say!(could_not_open_key_sent),
    }
}
