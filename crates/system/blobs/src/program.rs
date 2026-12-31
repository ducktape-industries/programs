//! The program: every op and every query, each handed to its rule. What a listener refused to hear
//! undoes nothing.

use abi::open::Open;

use ::program::tools::Tools;
use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};

use crate::rules::{bundle, held, index, put, receipt, release};
use crate::taken::taken;
use crate::{Op, PROGRAM, Query, Reply, storages};

pub struct Blobs;

impl Program for Blobs {
    const NAME: &'static str = PROGRAM;
    const FILLS: &'static [&'static str] = &[::program::abi::role::BLOBS];
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(crate::ANSWERS);
    const ENDS: &'static str = crate::tools::ENDS;
    const TABLES: &'static [::program::schema::Table] = crate::rules::TABLES;
    const WALKS: &'static [&'static str] =
        &moves::names::<{ crate::upgrade::MOVES.len() }>(crate::upgrade::MOVES);

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<crate::tools::Ops, crate::tools::Queries>()
    }

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, crate::upgrade::MOVES);
        Ok(())
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.ctx();
        moves::upgraded(ctx, crate::upgrade::MOVES, upgrade.from)?;
        crate::upgrade::upgraded(ctx)
    }

    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        let by_a_validators_node = matches!(op, Op::Receipt { .. } | Op::Stow { .. });
        if !by_a_validators_node {
            ctx.signed_by_an_account()?;
        }
        match op {
            Op::Put { blobs } => put(ctx, blobs),
            Op::Receipt { bundle } => receipt(ctx, bundle),
            Op::Taken { blobs } => taken(ctx, blobs),
            Op::Release { from, to, kind } => release(ctx, from, to, kind),
            Op::Index { limit } => index(ctx, limit),
            Op::List { storage } => storages::list(ctx, storage),
            Op::Unlist { name } => storages::unlist(ctx, name),
            Op::Copies { copies } => storages::copies(ctx, copies),
            Op::Stow { page } => storages::stow(ctx, page),
            Op::Stand { label, stopped } => storages::stand(ctx, label, stopped),
            Op::Offer { title } => storages::offer(ctx, title),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Held { blob } => Reply::Held(held(ctx, blob)?),
            Query::Bundle { n } => Reply::Bundle(bundle(ctx, n)?),
            Query::Storages => Reply::Storages(Open::of(&storages::storages(ctx)?)),
            Query::Stowed { blobs } => Reply::Stowed(storages::stowed(ctx, blobs)?),
            Query::Offers => Reply::Offers(storages::offers(ctx)?),
            Query::Stowage => Reply::Stowage(ctx.blob_stowage()?),
            Query::Readers => Reply::Readers(ctx.blob_readers()),
        })
    }
}
