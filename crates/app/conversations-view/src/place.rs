//! Where an open conversation sits: its place, `/` and its address's root key, the key its draft,
//! its scroll and its threads are kept under. A place the view did not make names no resource, and
//! conversations refuses its reads.
use conversations_contract::{Address, Part, Resource};

pub(crate) fn of_address(at: &Address) -> String {
    at.place_key()
}

pub(crate) fn of_root_key(root_key: &str) -> String {
    format!("/{root_key}")
}

pub(crate) fn address(id: &str) -> Address {
    Address::of_place_key(id).unwrap_or_else(|| Address::of(Resource::new("", "", "")))
}

pub(crate) fn resource(id: &str) -> Resource {
    address(id).resource
}

pub(crate) fn in_thread(id: &str, root: Option<u64>) -> Address {
    let mut at = address(id);
    if let Some(root) = root {
        let part = Part::new(conversations_contract::address::MESSAGE, &root.to_string());
        at.anchor.push(part);
    }
    at
}

pub(crate) fn threads(id: &str) -> bool {
    address(id).anchor.is_empty()
}

/// The room a conversation is, where it is one whole.
pub(crate) fn room(at: Address) -> Option<String> {
    let is_a_room = at.anchor.is_empty() && at.resource.kind == rooms_trait::ROOM;
    is_a_room.then_some(at.resource.id)
}
