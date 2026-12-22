use crate::Place;
use ::program::{Error, invalid};
use conversations_contract::{Address, Part};

pub fn of(at: &Address) -> String {
    match Place::of(at.clone(), None) {
        Place::Channel { channel } => channel,
        Place::Thread { .. } | Place::Resource { .. } | Place::Part { .. } => at.place_key(),
    }
}

pub fn address_of(room: &str) -> Result<Address, Error> {
    if room.starts_with('/') {
        return Address::of_place_key(room)
            .ok_or_else(|| invalid(format!("{room} names no conversations place")));
    }
    Ok(Address::of(chat_contract::room(room)))
}

pub fn thread_at(mut at: Address, root: Option<u64>) -> Address {
    if let Some(root) = root {
        let part = Part::new(conversations_contract::address::MESSAGE, &root.to_string());
        at.anchor.push(part);
    }
    at
}
