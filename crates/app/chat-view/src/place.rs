//! Where a conversation sits: chat's place for its address (`chat_contract::place`), a chat room by its
//! channel id or another resource's place by `/` and its root key. A message row is known by its
//! place (`of`) and its seq, whatever resource it was posted in.
use messaging_trait::{Address, Message, Resource};

pub(crate) fn of(row: &Message) -> String {
    of_root_key(&row.root_key())
}

pub(crate) fn of_root_key(root_key: &str) -> String {
    chat_contract::place(&chat_contract::address_of_root_key(root_key))
}

pub(crate) fn is_room(id: &str) -> bool {
    Address::of_place_key(id).is_none()
}

pub(crate) fn address(id: &str) -> Address {
    chat_contract::address_of_place(id)
}

pub(crate) fn resource(id: &str) -> Resource {
    address(id).resource
}

pub(crate) fn in_thread(id: &str, root: Option<u64>) -> Address {
    address(id).threaded(root)
}

pub(crate) fn is_part(id: &str) -> bool {
    !is_room(id) && !address(id).anchor.is_empty()
}
