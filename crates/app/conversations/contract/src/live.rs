//! The live room a conversation's typing goes through, one for a resource and all its parts, since
//! the program grants it by the resource (`PrepareLive`). A track's last segment begins with the
//! part it is under, and with nothing for the resource's own conversation.
use sha2::{Digest, Sha256};

use crate::{Address, Resource};

pub fn typing_room(resource: &Resource) -> String {
    format!("typing/{}", hashed(&resource.key()))
}

pub fn typing_part(at: &Address) -> String {
    match at.timeline() {
        [] => String::new(),
        parts => format!("{:.16}.", hashed(&crate::address::anchor_key(parts))),
    }
}

fn hashed(key: &str) -> String {
    program::abi::hex(&Sha256::digest(key.as_bytes()))
}
