//! forge: a git server as a ducktape program, `gitcore` (objects, packs,
//! walks, diffs, the wire) over `store`. The [`Forge`] program runs natively
//! over `program::MockHost` (tests, fixtures); its wasm exports are its program/ crate's.
//!
//! A write is an [`Op`] run as a [`Principal`] (the account the host
//! resolved, [`ExecCtx::sender_account`](program::ExecCtx::sender_account):
//! a key's, a program's own or the agent a program sends it for, never the
//! chain's), a read a [`Query`] answered by a [`Reply`]. The layout, in
//! reading order:
//!
//! - `forge-contract` (`contract/`): the wire and every table, re-exported here
//! - `program.rs`: [`Forge`], the program: the account resolved, then one
//!   match over every op and one over every query
//! - `state.rs`: reading and writing the tables
//! - `ops.rs`: the repository ops; `changes.rs` the change ops
//! - `queries.rs`, `reads.rs`, `diffs.rs`, `change_queries.rs`: the answers
//!   to its repository, object and change questions
//! - `objects.rs`: git objects over the store's blobs
//! - `description.rs`: [`describe()`], an op in a person's words

mod adopt;
mod conversation;
mod previews;

mod change_heads;
mod change_queries;
mod changes;
mod checks;
mod ci;
mod collect;
mod conflicts;
mod covers;
mod description;
mod diffs;
mod halo;
mod line;
mod links;
mod listing;
mod objects;
mod ops;
mod queries;
mod reach;
mod reads;
mod standings;
mod state;
mod told;
pub mod tool;
mod watchers;

mod program;

pub use collect::STAGE_ROOTED_BLOCKS;
pub use conflicts::merge_conflict_message;
pub use conversation::{NOTICE, change_conversation, change_named};
pub use description::describe;
pub use forge_contract::*;
pub use halo::ForgeHalo;
pub use links::{CodeLink, change_link, change_path, code_link, line_range};
pub use program::Forge;
pub use told::REVIEW;
