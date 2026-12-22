use crate::Emoji;
use store::{Kind, Map, Owned};

pub type RootKey = String;
pub type Seq = u64;
pub const MESSAGE_IDS: Map<String, Owned<(RootKey, Seq), Authored>> = Map::new("message-id/");

pub fn newest_first(n: u64) -> u64 {
    u64::MAX - n
}

pub struct Authored;

impl Kind for Authored {
    const KIND: &'static str = "chat.message";
}

impl Kind for Emoji {
    const KIND: &'static str = "chat.emoji";
}
