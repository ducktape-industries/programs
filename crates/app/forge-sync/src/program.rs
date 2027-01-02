//! The program: each op and query handed to its rule, and the forge-sync protocol's entry, through
//! which a linked network asks this forge's repositories, refs and packs and tells the packs it built.
use ::program::requires::{Halo, OnAComputer, Requires, WorksFor};
use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};
use abi::role::halo::Capability;
use forge_sync_protocol::{Code, PackOf, RefsPage, RepoIs};
use protocol::Peer;

use crate::state::{
    COMMANDS, COPIES, CUT, GIVEN, LIVE, MIRRORS, NEWEST, NEXT_ASK, NEXT_PACK, NEXT_WISH,
    NUMBERED_BEFORE, OFFERED, OPEN, PACKS, PENDING, PROVEN, PUBLISHED, SHARES, TAKING, UNSTAGING,
    WAITING, WISHES,
};
use crate::upgrade::{MOVES, carry_on, shut_to_older_builds};
use crate::{Op, PROGRAM, Query, Reply, offered, rules};

pub struct ForgeSync;

impl forge_sync_protocol::ForgeSync for ForgeSync {
    fn repo(ctx: &ExecCtx, peer: &Peer, repo: String) -> Result<Option<RepoIs>, Error> {
        rules::repo(ctx, peer, &repo)
    }

    fn refs(
        ctx: &ExecCtx,
        peer: &Peer,
        repo: String,
        after: Option<String>,
        limit: u32,
    ) -> Result<RefsPage, Error> {
        rules::refs(ctx, peer, repo, after, limit)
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

    fn pack_refs(
        ctx: &ExecCtx,
        peer: &Peer,
        repo: String,
        refs: Vec<String>,
        haves: Vec<String>,
        ask: u64,
    ) -> Result<PackOf, Error> {
        rules::pack_refs(ctx, peer, repo, refs, haves, ask)
    }

    fn pack_newest(
        ctx: &ExecCtx,
        peer: &Peer,
        repo: String,
        branch: String,
        held: Option<String>,
        ask: u64,
    ) -> Result<PackOf, Error> {
        rules::pack_newest(ctx, peer, repo, branch, held, ask)
    }

    fn parts(
        ctx: &ExecCtx,
        peer: &Peer,
        ask: u64,
        parts: Vec<Code>,
        cut: Vec<String>,
    ) -> Result<(), Error> {
        rules::parts(ctx, peer, ask, parts, cut)
    }

    fn unpackable(ctx: &ExecCtx, peer: &Peer, ask: u64, why: String) -> Result<(), Error> {
        rules::unpackable(ctx, peer, ask, why)
    }

    fn let_go(ctx: &ExecCtx, peer: &Peer, repo: String, ask: u64) -> Result<(), Error> {
        rules::let_go(ctx, peer, &repo, ask)
    }
}

impl Program for ForgeSync {
    const NAME: &'static str = PROGRAM;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(ForgeSync: subscriber_trait));
    const ASKS: ::program::implements::Traits = ::program::asks!();
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[
            forge_contract::ROLE,
            ::program::abi::role::CROSSPOND,
            ::program::abi::role::SCHEDULER,
            subscriptions_trait::NAME,
        ],
        halo: Some(Halo {
            grants: &[Capability::Submit],
            targets: &["blobs"],
            optional: &[Capability::Upload],
        }),
    };

    const ON_A_COMPUTER: Option<OnAComputer> = Some(OnAComputer {
        title: "Repository mirrors",
        says: "Packs repositories for linked workspaces that keep a copy.",
        works_for: WorksFor::Unasked,
    });

    const TABLES: &'static [::program::schema::Table] = &[
        MIRRORS.table(),
        PROVEN.table(),
        COMMANDS.table(),
        TAKING.table(),
        UNSTAGING.table(),
        NEXT_ASK.table(),
        WAITING.table(),
        PENDING.table(),
        COPIES.table(),
        CUT.table(),
        NUMBERED_BEFORE.table(),
        NEXT_PACK.table(),
        PACKS.table(),
        OPEN.table(),
        LIVE.table(),
        OFFERED.table(),
        NEWEST.table(),
        GIVEN.table(),
        SHARES.table(),
        PUBLISHED.table(),
        WISHES.table(),
        NEXT_WISH.table(),
        moves::TABLES[0],
        moves::TABLES[1],
        moves::TABLES[2],
        moves::TABLES[3],
        moves::TABLES[4],
    ];
    const WALKS: &'static [&'static str] = &moves::names::<{ MOVES.len() }>(MOVES);

    const CROSSPOND: Option<::program::crosspond::Entry> =
        Some(protocol::entry!(ForgeSync: forge_sync_protocol));

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        shut_to_older_builds(ctx);
        moves::founded(ctx, MOVES);
        Ok(())
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.may_wait();
        moves::upgraded(ctx, MOVES, upgrade.from)?;
        moves::land(ctx, &[], &Op::CarryOn, carry_on)
    }

    fn reply(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
        rules::replied(ctx, id, outcome)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Mirror { local } => Ok(Reply::Mirror(MIRRORS.get(ctx, &local)?)),
            Query::Mirrors { page } => Ok(Reply::Mirrors(rules::mirrors(ctx, &page)?)),
            Query::Pack { n } => Ok(Reply::Pack(PACKS.get(ctx, &n)?)),
            Query::Sharing { network } => Ok(Reply::Sharing(rules::sharing(ctx, &network)?)),
            Query::Published { page } => Ok(Reply::Published(rules::published(ctx, &page)?)),
            Query::Copied { network, repo } => {
                Ok(Reply::Copied(rules::copied(ctx, network, repo)?))
            }
            Query::LinkPreviews(ask) => {
                let labels = store::labels::answer(ctx, ask, |path| offered::label(ctx, path))?;
                Ok(Reply::LinkPreviews(labels))
            }
            Query::LinkActions { path, reader } => {
                Ok(Reply::LinkActions(offered::actions(ctx, &path, reader)?))
            }
        }
    }
}

impl Awaiting for ForgeSync {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        let ctx = &ctx;
        halo_role::signed_by_an_account_or_node(ctx)?;
        match op {
            Op::Mirror { local, link, repo } => rules::mirror(ctx, local, link, repo),
            Op::Repoint { local, link, repo } => rules::repoint(ctx, local, link, repo),
            Op::End { local } => rules::end(ctx, local),
            Op::Sync { local } => rules::sync(ctx, local),
            Op::Compare { local } => rules::compare(ctx, local),
            Op::Take { local } => rules::take(ctx, local),
            Op::Unstage { local } => rules::unstage(ctx, local),
            Op::Begin { n } => rules::begin(ctx, n),
            Op::Part { n, part } => rules::part(ctx, n, part),
            Op::Built { n } => rules::built(ctx, n),
            Op::BuiltCut { n, cut, from } => rules::built_cut(ctx, n, cut, from),
            Op::Unpackable { n, why } => rules::unbuilt(ctx, n, why),
            Op::Closed { link } => rules::closed(ctx, link),
            Op::Answered {
                local,
                ask,
                delivery,
            } => rules::answered(ctx, local, ask, delivery),
            Op::Carried { local, carried } => rules::carried(ctx, local, carried),
            Op::Share {
                network,
                repos,
                asked,
            } => rules::share(ctx, network, repos, asked),
            Op::Decline { network, asked } => rules::decline(ctx, network, asked),
            Op::AskOwners { network, asked } => rules::ask_owners(ctx, network, asked).await,
            Op::Voted {
                network,
                asked,
                brought,
            } => rules::voted(ctx, network, asked, brought),
            Op::Unshared { link, after } => rules::unshared(ctx, link, after),
            Op::Publish { repo, branch } => rules::publish(ctx, repo, branch),
            Op::Unpublished { after } => rules::unpublished(ctx, after),
            Op::Copy {
                network,
                repo,
                local,
            } => rules::copy(ctx, network, repo, local),
            Op::EndCopy { network, repo } => rules::end_copy(ctx, network, repo),
            Op::CarryOn => carry_on(ctx),
        }
    }
}
