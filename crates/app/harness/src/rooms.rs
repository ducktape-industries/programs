//! A conversation's place as harness keys it, harness's own `Place` being its one encoder: a chat
//! room's own timeline by its channel id, any other place by '/' and its conversations root key,
//! so harness hears, routes and posts at a resource's part as it does at a chat room.
use ::program::{Error, invalid};
use conversations::{Address, MsgRow, Part};

use crate::Place;

pub(crate) fn room(row: &MsgRow) -> String {
    chat::room_of(&row.root_key).unwrap_or_else(|| format!("/{}", row.root_key))
}

pub(crate) fn address(row: &MsgRow) -> Result<Address, Error> {
    Address::of_root_key(&row.root_key).ok_or_else(|| {
        invalid(format!(
            "message {} sits at no conversations place",
            row.message_id
        ))
    })
}

pub(crate) fn of(at: &Address) -> String {
    match Place::of(at.clone(), None) {
        Place::Channel { channel } => channel,
        Place::Thread { .. } | Place::Resource { .. } | Place::Part { .. } => at.place_key(),
    }
}

pub(crate) fn address_of(room: &str) -> Result<Address, Error> {
    if room.starts_with('/') {
        return Address::of_place_key(room)
            .ok_or_else(|| invalid(format!("{room} names no conversations place")));
    }
    Ok(Address::of(chat::room(room)))
}

pub(crate) fn thread_at(mut at: Address, root: Option<u64>) -> Address {
    if let Some(root) = root {
        let part = Part::new(conversations::address::MESSAGE, &root.to_string());
        at.anchor.push(part);
    }
    at
}
