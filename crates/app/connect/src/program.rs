//! The program: init opens the door's lane once, then one match over every op and one over every
//! query, each handed to its rule.
use ::program::requires::{Halo, OnAComputer, Requires, WorksFor};
use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, Program, QueryCtx};
use abi::role::halo::Capability;
use halo_role::Class;

use crate::calls::{brought, called, calls, handed, send};
use crate::rules::{
    act, approve, connected, decline, disconnect, holds, issue, live, reader, registered, renew,
    request, revoke, used, waits_at,
};
use crate::state::{REQUESTS, TABLES};
use crate::upgrade::{MOVES, carry_on};
use crate::{LANE, Op, PROGRAM, Query, Reply, TokenView};

pub struct Connect;

fn open_lanes(ctx: &ExecCtx) -> Result<(), Error> {
    halo_role::open_lane(ctx, LANE, Class::Client)
}

impl Program for Connect {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[approvals_trait::NAME, "notifications"],
        halo: Some(Halo {
            grants: &[
                Capability::Http,
                Capability::Lane,
                Capability::Secrets,
                Capability::Submit,
            ],
            targets: &[],
            optional: &[],
        }),
    };

    const ON_A_COMPUTER: Option<OnAComputer> = Some(OnAComputer {
        title: "Outside agents",
        says: "Lets Claude, ChatGPT and other products work here.",
        works_for: WorksFor::Unasked,
    });
    const TABLES: &'static [::program::schema::Table] = TABLES;
    const WALKS: &'static [&'static str] = &moves::names::<{ MOVES.len() }>(MOVES);
    const LANDS_AFTER: &'static [&'static str] = &[
        "ducktape-industries/compute",
        "ducktape-industries/egress",
        "ducktape-industries/model",
        "ducktape-industries/rank",
        "ducktape-industries/workspace",
    ];

    const ASKS: ::program::implements::Traits = ::program::asks!();

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, MOVES);
        open_lanes(ctx)
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.may_wait();
        moves::upgraded(ctx, MOVES, upgrade.from)?;
        open_lanes(ctx)?;
        moves::land(ctx, &[], &Op::CarryOn, carry_on)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Client { id } => Ok(Reply::Client(registered(ctx, &id)?)),
            Query::Request { id } => Ok(Reply::Request(REQUESTS.get(ctx, &id)?.map(Box::new))),
            Query::Token { hash } => {
                let asker = ctx.env().signer().unwrap_or_default();
                Ok(Reply::Token(live(ctx, &hash, &asker)?.map(TokenView::of)))
            }
            Query::Connected { by, page } => Ok(Reply::Connected(connected(ctx, by, page)?)),
            Query::Called { token, call } => Ok(Reply::Called(called(ctx, token, call)?)),
            Query::Calls { token, page } => Ok(Reply::Calls(calls(ctx, token, &page)?)),
            Query::Waits { door } => Ok(Reply::Waits(waits_at(ctx, &door)?)),
            Query::Holds { token } => Ok(Reply::Holds(holds(ctx, &token)?)),
        }
    }
}

impl Awaiting for Connect {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        halo_role::signed_by_an_account_or_node(&ctx)?;
        if connect_contract::counts(&op) {
            identity_role::by_guard(&ctx)?;
        }
        match op {
            Op::Request(asking) => request(ctx, asking).await,
            Op::Approve { id } => approve(ctx, id).await,
            Op::Decline { id } => decline(&ctx, id),
            Op::Issue(issuing) => issue(&ctx, issuing),
            Op::Refresh {
                refresh,
                client,
                access,
                new_refresh,
            } => renew(&ctx, refresh, client, access, new_refresh),
            #[allow(deprecated)]
            Op::Act {
                token,
                resource,
                target,
                payload,
            } => act(ctx, token, resource, target, payload).await,
            Op::Disconnect { account } => disconnect(ctx, account).await,
            Op::Revoke { token } => revoke(&ctx, token),
            Op::Reader {
                token,
                resource,
                key,
            } => reader(ctx, token, resource, key).await,
            Op::OpenLanes => open_lanes(&ctx),
            Op::Send {
                token,
                resource,
                target,
                payload,
                call,
            } => {
                let account = used(&ctx, &token, &resource)?.account;
                send(ctx, (token, call), account, target, payload).await
            }
            Op::Handed { token, call } => handed(&ctx, token, call),
            Op::Brought { brought: came } => brought(&ctx, came),
            Op::Beside => Ok(()),
            Op::CarryOn => carry_on(&ctx),
        }
    }
}
