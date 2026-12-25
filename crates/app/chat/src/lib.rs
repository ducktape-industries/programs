//! The `chat` program: rooms, direct rooms, their seats and the names the sidebar shows. Each
//! room's messages are a conversation of the conversations program, which asks chat who reads
//! and posts in it.
mod adopt;
mod arrivals;
mod arriving;
mod delivery;
mod description;
mod discussed;
mod finding;
mod gate;
mod held;
mod joined;
mod linked;
mod newcomers;
mod opened;
mod ops;
mod origin;
mod previews;
mod program;
mod queries;
mod reader;
mod rules;
mod sealing;
mod shown;
mod state;
#[cfg(test)]
mod tests;
mod unjoined;
mod upgrade;
mod whose;
mod workspace;

pub use chat_contract::*;
use conversations_contract::Block;
pub use description::describe;
pub use linked::{copied, copy_id};
pub use program::Chat;

pub const OWNED: [&str; 1] = [<ChannelRow as store::Kind>::KIND];

pub fn announced_as() -> Vec<u8> {
    vec![87]
}

pub fn embedded_path(at: &conversations_contract::Address, seq: u64) -> Vec<String> {
    conversations_contract::link::chat_path(conversations_contract::link::CHAT_EMBEDDED, at, seq)
}

pub const ROLE: &str = "chat";

pub const LISTED: &str = "listed";

pub const INVOLVED: &str = "involved";

pub fn pond_welcome(greeting: Vec<Block>) -> Vec<u8> {
    let whole = abi::encode(&Op::Pond { greeting, link: 0 });
    let tail = abi::encode(&LinkId::default()).len();
    whole[..whole.len() - tail].to_vec()
}
