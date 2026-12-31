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
//!   match over every op and one over every query; `already.rs`: the ops that ask for what stands
//! - `state.rs`: reading and writing the tables
//! - `ops.rs`: the repository ops; `changes.rs` the change ops
//! - `queries.rs`, `reads.rs`, `diffs.rs`, `change_queries.rs`: the answers
//!   to its repository, object and change questions; `changed_files.rs`: the files a diff lists
//! - `merging.rs`: the op that merges a change where it stands, or what stands in its way
//! - `approval.rs`: whether a change is approved, announced as it moves
//! - `ci.rs`: what the program in the role `ci` is told; `ends.rs`: when an op's work is over
//! - `objects.rs`: git objects over the store's blobs; `file_limit.rs`: the most bytes a new file
//!   holds, asked of every blob before it is stored
//! - `held.rs`: the objects forge holds, by their ids; `counts.rs`: how often each is named, and what goes;
//!   `roots.rs`, `stages.rs`: what forge keeps them for
//! - `placing.rs`: each commit's place on its spine, given a block after a ref reaches it;
//!   `spine.rs`: histories read by those places; `made_from.rs`: read as a merge reads them
//! - `description.rs`: [`describe()`], an op in a person's words
//! - `finding.rs`: what a search over every program finds here by name; `inside.rs`: what it finds in the
//!   text of files
mod admits;
mod already;
mod announced;
mod apart;
mod approval;
mod bringing;
mod by_trait;
mod change_heads;
mod change_lists;
mod change_queries;
mod changed_files;
mod changes;
mod checks;
mod ci;
mod conflicts;
mod conversation;
mod copies;
mod counts;
mod covers;
mod description;
mod diffs;
mod ends;
mod figures;
mod file_limit;
mod finding;
mod folder;
mod held;
mod inside;
mod kept;
mod let_checks_go;
mod line;
mod link_ends;
mod links;
mod listing;
mod made_from;
mod merge_times;
mod merging;
mod objects;
mod one_run;
mod ops;
mod placing;
mod previews;
mod program;
mod queries;
mod reads;
mod roots;
mod spine;
mod stages;
mod standings;
mod state;
mod things;
mod told;
pub mod tool;
mod upgrade;
mod watchers;

pub use conflicts::merge_conflict_message;
pub use description::describe;
pub use forge_contract::*;
pub use links::{CodeLink, code_link};
pub use program::Forge;

sentence::sentences!();
