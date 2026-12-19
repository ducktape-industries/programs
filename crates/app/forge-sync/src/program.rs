//! The program: each op and query handed to its rule, and the forge-sync protocol's entry, through
//! which a linked network asks this forge's refs and packs and tells the packs it built.
use ::program::tools::Tools;
use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};
use forge_sync_protocol::{Answer, Code, ForgeSyncPeer, RefsPage};
use protocol::{Peer, Speaks};

use crate::rules;
use crate::state::{
    COMMANDS, LIVE, MIRRORS, NEXT_ASK, NEXT_PACK, OPEN, PACKS, PENDING, PROVEN, WAITING,
};
use crate::{Op, PROGRAM, Query, Reply};

pub struct ForgeSync;

impl ForgeSyncPeer for ForgeSync {
    fn refs(
        ctx: &ExecCtx,
        _peer: &Peer,
        repo: String,
        after: Option<String>,
        limit: u32,
    ) -> Result<RefsPage, Error> {
        rules::refs(ctx, repo, after, limit)
    }

    fn pack(
        ctx: &ExecCtx,
        peer: &Peer,
        repo: String,
        wants: Vec<String>,
        haves: Vec<String>,
        ask: u64,
    ) -> Result<u64, Error> {
        rules::pack(ctx, peer, repo, wants, haves, ask)
    }

    fn packed(ctx: &ExecCtx, peer: &Peer, ask: u64, pack: Code) -> Result<(), Error> {
        rules::packed(ctx, peer, ask, pack)
    }

    fn unpackable(ctx: &ExecCtx, peer: &Peer, ask: u64, why: String) -> Result<(), Error> {
        rules::unpackable(ctx, peer, ask, why)
    }
}

impl Speaks<forge_sync_protocol::ForgeSync> for ForgeSync {
    fn take(ctx: &ExecCtx, peer: &Peer, op: forge_sync_protocol::Op) -> Result<Answer, Error> {
        forge_sync_protocol::take::<ForgeSync>(ctx, peer, op)
    }
}

impl Program for ForgeSync {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;

    const TABLES: &'static [::program::schema::Table] = &[
        MIRRORS.table(),
        PROVEN.table(),
        COMMANDS.table(),
        NEXT_ASK.table(),
        WAITING.table(),
        PENDING.table(),
        NEXT_PACK.table(),
        PACKS.table(),
        OPEN.table(),
        LIVE.table(),
    ];

    const CROSSPOND: Option<::program::crosspond::Entry> =
        Some(protocol::entry!(ForgeSync: forge_sync_protocol::ForgeSync));

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::Mirror {
                local,
                link,
                repo,
                hash,
            } => rules::mirror(ctx, local, link, repo, hash),
            Op::Sync { local } => rules::sync(ctx, local),
            Op::Compare { local } => rules::compare(ctx, local),
            Op::Built { n, pack } => rules::built(ctx, n, pack),
            Op::Unpackable { n, why } => rules::unbuilt(ctx, n, why),
            Op::Answered {
                local,
                ask,
                delivery,
            } => rules::answered(ctx, local, ask, delivery),
            Op::Carried { local, carried } => rules::carried(ctx, local, carried),
        }
    }

    fn reply(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
        rules::replied(ctx, id, outcome)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Mirror { local } => Ok(Reply::Mirror(MIRRORS.get(ctx, &local)?)),
            Query::Mirrors { page } => Ok(Reply::Mirrors(rules::mirrors(ctx, &page)?)),
            Query::Pack { n } => Ok(Reply::Pack(PACKS.get(ctx, &n)?)),
        }
    }
}
