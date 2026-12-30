//! A second program in the role `blobs`, for tests: beside who offers storages it keeps the rows a node
//! reads and no other, so what is held, and by whose bundle, is worked out from the bundles that name a
//! blob each time it is asked. The vote names every storage at once. It shares nothing with the blobs
//! program but the role.
mod custody;
mod storages;
#[cfg(test)]
mod tests;

use abi::BlobId;
use abi::open::Open;
use blob::contract::storage::{
    COPIES, Label, Page, SAID, STANDINGS, STORAGES, STOWING, Standing, Storage, Stowing,
};
use blob::contract::{BUNDLES, INDEX, NEXT};
use blobs_role::{Bundle, Entry, Query, Released, Reply};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::schema::{Table, table_at};
use program::tools::Tools;
use program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};

/// What the role is asked, and one op of this program's own.
#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Described,
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(role = blobs_role::Op, ends = later, returns = u64)]
    Put { blobs: Vec<Entry> } = 0,
    #[tool_op(role = blobs_role::Op, ends = at_once)]
    Receipt { bundle: u64 } = 1,
    #[tool_op(role = blobs_role::Op, ends = at_once, returns = u64)]
    Taken { blobs: Vec<BlobId> } = 2,
    #[tool_op(role = blobs_role::Op, ends = at_once, returns = Released)]
    Release { from: u64, to: u64, kind: String } = 3,
    #[tool_op(role = blobs_role::Op, ends = at_once)]
    Stow { page: Page } = 8,
    #[tool_op(role = blobs_role::Op, ends = at_once)]
    Stand {
        label: Label,
        stopped: Option<String>,
    } = 9,
    #[tool_op(role = blobs_role::Op, ends = at_once)]
    Offer { title: Option<String> } = 10,
    /// The vote says where bodies are kept, which the role only asks.
    #[tool_op(ends = at_once, description = "Name every storage the network keeps bodies in, and how many of them must have a body before a validator deletes its own, 0 for never. Each is run by a program that offers storages (Offer). A storage left out is off the list, and what it has stays there. The validators' vote alone.", example = keep_in)]
    KeepIn { storages: Vec<Storage>, copies: u32 } = 128,
}

fn keep_in() -> Op {
    Op::KeepIn {
        storages: vec![Storage {
            name: "archive".into(),
            label: [0x21; 32],
            program: "storage-folder".into(),
            node: vec![0x35; 32],
            lane: "storage-folder/bodies".into(),
        }],
        copies: 1,
    }
}

/// The title each program offers its storages under.
const OFFERED: &[u8] = b"offered/";

pub struct Cellar;

impl Program for Cellar {
    const NAME: &'static str = "cellar";
    const FILLS: &'static [&'static str] = &[abi::role::BLOBS];
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [Table] = &[
        table_at::<Bundle>(BUNDLES),
        table_at::<()>(INDEX),
        table_at::<u64>(NEXT),
        table_at::<Storage>(STORAGES),
        table_at::<Standing>(STANDINGS),
        table_at::<u32>(COPIES),
        table_at::<Stowing>(STOWING),
        table_at::<BlobId>(SAID),
        table_at::<String>(OFFERED),
    ];

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::Put { blobs } => custody::put(ctx, blobs),
            Op::Receipt { bundle } => custody::receipt(ctx, bundle),
            Op::Taken { blobs } => custody::taken(ctx, blobs),
            Op::Release { from, to, kind } => custody::release(ctx, from, to, &kind),
            Op::Stow { page } => storages::stow(ctx, page),
            Op::Stand { label, stopped } => storages::stand(ctx, label, stopped),
            Op::Offer { title } => storages::offer(ctx, title),
            Op::KeepIn { storages, copies } => storages::keep_in(ctx, storages, copies),
        }
    }

    /// What awaits refuses to hear undoes no put.
    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Held { blob } => Reply::Held(custody::held(ctx, &blob)?),
            Query::Bundle { n } => Reply::Bundle(custody::bundle(ctx, n)?),
            Query::Storages => Reply::Storages(Open::of(&storages::storages(ctx)?)),
            Query::Stowed { blobs } => Reply::Stowed(storages::stowed(ctx, blobs)?),
        })
    }
}
