//! The `chat` program: rooms, direct rooms, their seats and the names the sidebar shows. Each
//! room's messages are a conversation of the conversations program, which asks chat who reads
//! and posts in it.
mod arrivals;
mod arriving;
mod by_trait;
mod delivery;
mod description;
mod discussed;
mod finding;
mod gate;
mod hearing;
mod held;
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
mod things;
mod tool_answer;
mod upgrade;
mod whose;
mod workspace;

pub use by_trait::describe_by_trait;
pub use chat_contract::*;
pub use description::describe;
pub use program::Chat;

pub const OWNED: [&str; 1] = [<ChannelRow as store::Kind>::KIND];

pub fn embedded_path(at: &conversations_contract::Address, seq: u64) -> Vec<String> {
    conversations_contract::link::chat_path(conversations_contract::link::CHAT_EMBEDDED, at, seq)
}

pub const ROLE: &str = "chat";

pub const LISTED: &str = "listed";

pub const INVOLVED: &str = "involved";
