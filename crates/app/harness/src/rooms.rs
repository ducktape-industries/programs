//! A conversation's room as harness keys it: chat's place for the row's address (a chat room by
//! its id, any other place by '/' and its root key), so harness hears, routes and posts at a
//! resource's part as it does at a chat room.
use conversations::{Address, MsgRow, Part};

pub(crate) fn room(row: &MsgRow) -> String {
    chat::place(&address(row))
}

pub(crate) fn address(row: &MsgRow) -> Address {
    chat::address_of_root_key(&row.root_key)
}

pub(crate) fn of(at: &Address) -> String {
    chat::place(at)
}

pub(crate) fn address_of(room: &str) -> Address {
    chat::address_of_place(room)
}

pub(crate) fn thread_at(mut at: Address, root: Option<u64>) -> Address {
    if let Some(root) = root {
        let part = Part::new(conversations::address::MESSAGE, &root.to_string());
        at.anchor.push(part);
    }
    at
}
