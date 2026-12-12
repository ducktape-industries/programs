//! Where an open conversation sits: chat's place for its address (`chat::place`), a chat room by
//! its channel id or another resource's place by `/` and its root key.
use conversations::{Address, Part, Resource};

/// The room a message row was posted in, by its root key; empty for another resource's place.
pub(crate) fn room_id(row: &conversations::MsgRow) -> String {
    chat::room_of(&row.root_key).unwrap_or_default()
}

pub(crate) fn of_root_key(root_key: &str) -> String {
    chat::place(&chat::address_of_root_key(root_key))
}

pub(crate) fn is_room(id: &str) -> bool {
    Address::of_place_key(id).is_none()
}

pub(crate) fn address(id: &str) -> Address {
    chat::address_of_place(id)
}

pub(crate) fn resource(id: &str) -> Resource {
    address(id).resource
}

pub(crate) fn in_thread(id: &str, root: Option<u64>) -> Address {
    let mut at = address(id);
    if let Some(root) = root {
        let part = Part::new(conversations::address::MESSAGE, &root.to_string());
        at.anchor.push(part);
    }
    at
}

pub(crate) fn is_part(id: &str) -> bool {
    !is_room(id) && !address(id).anchor.is_empty()
}
