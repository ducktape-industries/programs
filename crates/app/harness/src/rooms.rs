//! A conversation's place as harness keys it, harness's own `Place` being its one encoder: a chat
//! room's own timeline by its channel id, any other place by '/' and its conversations root key,
//! so harness hears, routes and posts at a resource's part as it does at a chat room.
use ::program::{Error, invalid};
pub(crate) use harness_contract::{address_of, of, thread_at};

use conversations_contract::{Address, MsgRow};

pub(crate) fn room(row: &MsgRow) -> String {
    chat_contract::room_of(&row.root_key).unwrap_or_else(|| format!("/{}", row.root_key))
}

pub(crate) fn address(row: &MsgRow) -> Result<Address, Error> {
    Address::of_root_key(&row.root_key).ok_or_else(|| {
        invalid(format!(
            "message {} sits at no conversations place",
            row.message_id
        ))
    })
}
