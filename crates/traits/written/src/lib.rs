//! The `written` trait: a program is told of each write at its own resources, in the act that writes
//! it, so what it refuses is not written. Whoever keeps the conversations (`messaging`) tells it, and
//! asks it first which of its resources it wants to be told of.
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use messaging_trait::{AccountNumber, Block, Principal, Resource};
use program::within::{asked_of, call_of};
use program::{Error, ExecCtx, QueryCtx, unauthorized};

program::within!("written", of_an_address);

/// One write: which message, whose act, and what it did.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Written {
    pub resource: Resource,
    pub seq: u64,
    pub message_id: String,
    pub author: Principal,
    pub did: Open<Did>,
}

/// A block the hearing program was built before leaves the rest of the write read.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Did {
    /// A new message. `thread` is the id of the message it answers.
    Posted {
        thread: Option<String>,
        blocks: Open<Vec<Block>>,
        notice: bool,
        mentions: Vec<AccountNumber>,
    } = 0,
    /// Its blocks written again.
    Edited { blocks: Open<Vec<Block>> } = 1,
    /// Taken back.
    Deleted = 2,
    /// A reaction put on or taken off.
    Reacted { emoji: String, on: bool } = 3,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    Written(crate::Written) = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// Whether the program wants to be told of what is written at this resource of its own. It is
    /// asked again each time the program says that who reads or writes there changed (`messaging`).
    Hears { kind: String, id: String } = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Hears(bool) = 0,
}

/// What a program does to be told of the writes at its resources.
pub trait Hearer {
    fn hears(ctx: &QueryCtx, kind: &str, id: &str) -> Result<bool, Error>;
    fn written(ctx: &ExecCtx, written: Written) -> Result<(), Error>;
}

pub fn take<H: Hearer>(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    if !messaging_trait::asks(ctx)? {
        return Err(unauthorized(format!(
            "only whoever keeps the conversations tells {} what was written",
            ctx.env().program
        )));
    }
    let Op::Written(written) = op;
    H::written(ctx, written)
}

pub fn answer<H: Hearer>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    let Query::Hears { kind, id } = query;
    H::hears(ctx, &kind, &id).map(Reply::Hears)
}

/// Whether the resource's program wants to be told: one that knows nothing of the trait does not.
pub fn hears(ctx: &QueryCtx, resource: &Resource) -> Result<bool, Error> {
    let asked = Query::Hears {
        kind: resource.kind.clone(),
        id: resource.id.clone(),
    };
    let heard = asked_of::<Op>(ctx, resource.program.clone(), &asked)?;
    Ok(matches!(heard, Some(Reply::Hears(true))))
}

/// Tells the resource's program, whose refusal undoes the write.
pub fn tell(ctx: &ExecCtx, written: Written) {
    let program = written.resource.program.clone();
    let _ = call_of(ctx, program, &Op::Written(written));
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
