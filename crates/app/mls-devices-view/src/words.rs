//! What the page says of how a device stands, and of the press that goes on without waiting.
use mls_client::{HasKey, Listed, Stands};

/// The press where a device waits, with the question before it.
pub(crate) struct Press {
    pub(crate) label: &'static str,
    pub(crate) asked: &'static str,
    pub(crate) said: &'static str,
}

pub(crate) fn unread(what: &str, why: &str) -> String {
    format!("{what}: {why}")
}

/// How this device stands, and what comes of it.
pub(crate) fn stands(stands: Stands) -> (&'static str, &'static str) {
    match stands {
        Stands::Within => (
            say!(this_device_has_your_key),
            say!(what_is_encrypted_for_you),
        ),
        Stands::Opens => (
            say!(this_device_has_your_key),
            say!(opens_until_the_next_key),
        ),
        Stands::Waits => (
            say!(this_device_waits_for_your),
            say!(comes_by_itself_once_a),
        ),
        Stands::AnotherApp => (
            say!(another_copy_gets_your_key),
            say!(two_copies_are_signed_in),
        ),
        Stands::SameAppElsewhere => (say!(this_app_has_fallen_behind), say!(copied_or_put_back)),
    }
}

pub(crate) fn press(stands: Stands) -> Option<Press> {
    match stands {
        Stands::Within | Stands::Opens => None,
        Stands::AnotherApp => Some(Press {
            label: say!(use_this_copy),
            asked: say!(ask_use_this_copy),
            said: say!(the_other_copy_stops),
        }),
        Stands::Waits | Stands::SameAppElsewhere => Some(Press {
            label: say!(make_a_new_key),
            asked: say!(ask_make_a_new_key),
            said: say!(what_comes_from_now_on),
        }),
    }
}

pub(crate) fn name(device: &Listed) -> String {
    match &device.label {
        Some(label) => label.clone(),
        None => say!(device_index, index = device.index + 1),
    }
}

/// What a device's row says: of this one how the page found it, of another what the network knows.
pub(crate) fn device(key: HasKey, this: Option<Stands>) -> &'static str {
    match (this, key) {
        (Some(Stands::AnotherApp), _) => say!(another_copy_has_the_key),
        (Some(Stands::SameAppElsewhere), _) => say!(has_fallen_behind),
        (Some(Stands::Within | Stands::Opens), _) | (None, HasKey::Has) => say!(has_the_key),
        (Some(Stands::Waits), _) | (None, HasKey::Waits) => say!(waits_for_a_device_that),
        (None, HasKey::Unopened) => say!(gets_key_after_opening_app),
    }
}
