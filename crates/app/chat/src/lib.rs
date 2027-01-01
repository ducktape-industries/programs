//! The `chat` program: rooms, direct rooms, their seats and the names the sidebar shows. What is said
//! in a room is kept by whichever program keeps the network's conversations (`messaging`), which asks
//! chat who reads and posts there and tells it each write.
#[macro_use(say)]
extern crate sentence as _;

mod arrivals;
mod arriving;
mod by_trait;
mod confirming;
mod deeds;
mod delivery;
mod description;
mod discussed;
mod finding;
mod gate;
mod hearing;
mod keyed;
mod linked;
mod networks;
mod newcomers;
mod old_seats;
mod opened;
mod ops;
mod origin;
mod people;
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
mod things;
mod tool_answer;
mod upgrade;
mod whose;
mod workspace;

pub use by_trait::describe_by_trait;
pub use chat_contract::*;
pub use description::describe;
pub use program::Chat;

pub fn embedded_path(at: &conversations_contract::Address, seq: u64) -> Vec<String> {
    conversations_contract::link::chat_path(chat_contract::CHAT_EMBEDDED, at, seq)
}

pub const ROLE: &str = "chat";

pub const LISTED: &str = "listed";

pub const INVOLVED: &str = "involved";

sentence::sentences!();
