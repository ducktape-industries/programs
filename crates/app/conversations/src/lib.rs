//! The conversations program: every conversation on the network, kept at the address of the
//! resource it is about, with its messages, threads, reactions, read state and sealing.
//! A write is an [`Op`], a read a [`Query`] answered by a [`Reply`], all borsh.
mod across;
mod asked;
mod attached;
pub mod attributed;
mod blocked;
mod by_trait;
mod carried;
mod custom_emoji;
mod description;
mod discussion;
mod drafts;
mod emoji;
mod finding;
pub mod foreign;
mod gate;
pub mod hearing;
mod in_person;
mod index;
mod involved;
mod joined;
mod leases;
mod legacy;
mod linking;
mod listen;
mod live;
mod mentions;
mod moved;
mod names;
mod opened;
mod ops;
mod order;
mod origin;
mod parent;
mod previews;
mod program;
mod queries;
mod quoted;
mod reader;
mod refused;
mod repliers;
mod reports;
pub mod reread;
mod retired;
mod rules;
mod saved;
mod sealed;
mod sealed_files;
mod searched;
mod seats;
mod spoken;
mod started;
mod state;
#[cfg(test)]
mod tests;
mod thread_links;
mod tool_answer;
mod upgrade;
mod voices;
mod waiting;
mod watchers;
mod web_pages;
mod worded;
mod writers;

pub use by_trait::describe_by_trait;
pub use conversations_contract::*;
pub use description::describe;
pub use gate::message_key;
pub use mentions::names_an_account;
pub use program::Conversations;
pub use searched::tags;

pub const OWNED: [&str; 1] = [<state::Authored as store::Kind>::KIND];

pub type QuoteRow = ((String, u64), Option<MsgRow>);
