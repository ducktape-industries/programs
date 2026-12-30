//! The `forge` trait: what the program that keeps a network's code answers the others there of the
//! commits it holds, what it announces of its repositories, and how a link names a change there. New
//! code of a program is held to what runs under its name by how the commits the two were built from
//! stand to each other.
mod heard;
pub mod links;

pub use heard::{CheckState, CommitStatus, Revision, Verdict, Watched};
pub use links::{CHANGE_KIND, COMMIT_KIND, REVIEW_KIND, change_id, change_link, commit_id};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::within::{Nothing, ask, filled_by};
use program::{Error, ExecCtx, QueryCtx};

program::within!("forge");

/// The kind of a blob that brings a push its git objects. It is used as the op that names it runs, so
/// nobody holds one after.
pub const PACK: &str = "pack";

/// Nothing is done to a program by this trait: it is only asked.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Op(pub Nothing);

/// How a commit stands to an older one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Lineage {
    /// None of the repositories asked about holds the older commit, so nobody here can say.
    Unknown = 0,
    /// The older one's repository doesn't hold the newer.
    Unheld = 1,
    /// The newer is the older, or was built on it.
    Descends = 2,
    /// The older was built on the newer.
    Precedes = 3,
    /// Neither was built on the other.
    Apart = 4,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// How `next` stands to `live`, each by its full commit id, in the first of these repositories
    /// that holds `live`. A name no repository has, or an id that is no commit there, is passed over.
    Lineage {
        repos: Vec<String>,
        live: String,
        next: String,
    } = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Lineage(Lineage) = 0,
}

pub trait Forge {
    fn lineage(ctx: &QueryCtx, repos: &[String], live: &str, next: &str) -> Result<Lineage, Error>;
}

pub fn take<T: Forge>(_: &ExecCtx, op: Op) -> Result<(), Error> {
    match op.0 {}
}

pub fn answer<T: Forge>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Lineage { repos, live, next } => {
            T::lineage(ctx, &repos, &live, &next).map(Reply::Lineage)
        }
    }
}

/// `Unknown` too on a network that seats no program at the role, which holds no commit.
pub fn lineage(
    ctx: &QueryCtx,
    repos: Vec<String>,
    live: String,
    next: String,
) -> Result<Lineage, Error> {
    if filled_by::<Op>(ctx).is_none() {
        return Ok(Lineage::Unknown);
    }
    let Reply::Lineage(lineage) = ask::<Op>(ctx, &Query::Lineage { repos, live, next })?;
    Ok(lineage)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
