//! A conversation's place as harness keys it, harness's own `Place` being its one encoder: a chat
//! room's own timeline by its channel id, any other place by '/' and its conversations root key,
//! so harness hears, routes and posts at a resource's part as it does at a chat room.
pub(crate) use harness_contract::{address_of, of, thread_at};

use messaging_trait::{Address, Message};

/// The timeline a message is said in, a thread's reply too.
pub(crate) fn address(said: &Message) -> Address {
    Address::at(said.at.resource.clone(), said.at.timeline().to_vec())
}

pub(crate) fn room(said: &Message) -> String {
    of(&address(said))
}
