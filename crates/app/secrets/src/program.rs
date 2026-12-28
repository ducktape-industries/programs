//! The program: one match over every op and one over every query, each handed to its rule.
use ::program::requires::{Halo, OnAComputer, Requires};
use ::program::tools::Tools;
use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx, invalid};
use abi::role::halo::Capability;

use crate::asks::{
    answer, approve, ask, ask_row, asks, asks_of, close, decline, open_asks, unanswerable,
};
use crate::following::follow;
use crate::noticed::words;
use crate::readers::{may_read, offer, offered, offered_to, shared, withdraw};
use crate::rules::{create, refs, relabel, remove, secret, set_access};
use crate::vault::{
    deleted, deleting, dropped, held, held_by, holder, left, store, unplaced, unplaced_holders,
    untaken, value, values_of, vault, waiting_for,
};
use crate::{Op, PROGRAM, Query, Reply, SecretRef, UNNUMBERED, ValueRef};

const SEALED_ANSWERS: &str = "a value waits for the vault sealed with the name of its secret: Sealed lists it, for a vault that reads that name";

pub struct Secrets;

fn unnumbered(secrets: Vec<SecretRef>) -> Vec<ValueRef> {
    let value = UNNUMBERED;
    (secrets.into_iter())
        .map(|SecretRef { owner, name }| ValueRef { owner, name, value })
        .collect()
}

impl Program for Secrets {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[ownership_contract::PROGRAM],
        roles: &[
            notifications_contract::ROLE,
            ::program::abi::role::APPROVALS,
        ],
        halo: Some(Halo {
            grants: &[Capability::Lane, Capability::Secrets, Capability::Submit],
            targets: &[],
            optional: &[],
        }),
    };

    const ON_A_COMPUTER: Option<OnAComputer> = Some(OnAComputer {
        title: "Secrets",
        says: "Keeps the passwords and keys people stored.",
        has_switch: false,
    });
    const TABLES: &'static [::program::schema::Table] = crate::state::TABLES;
    const WALKS: &'static [&'static str] =
        &moves::names::<{ crate::upgrade::MOVES.len() }>(crate::upgrade::MOVES);

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, crate::upgrade::MOVES);
        crate::upgrade::begins(ctx)
    }

    fn reply(_ctx: &ExecCtx, _id: &MessageId, _outcome: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.ctx();
        moves::upgraded(ctx, crate::upgrade::MOVES, upgrade.from);
        crate::upgrade::upgraded(ctx)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        halo_contract::signed_by_an_account_or_node(ctx)?;
        match op {
            Op::Create {
                name,
                kind,
                label,
                access,
            } => create(ctx, (ctx.sender_account()?, name), kind, label, access),
            Op::SetAccess { name, access } => {
                set_access(ctx, (ctx.sender_account()?, name), access)
            }
            Op::Relabel { name, label } => relabel(ctx, (ctx.sender_account()?, name), label),
            Op::Remove { name } => remove(ctx, (ctx.sender_account()?, name)),
            Op::Offer { name, accounts } => offer(ctx, (ctx.sender_account()?, name), &accounts),
            Op::Withdraw { name, accounts } => {
                withdraw(ctx, (ctx.sender_account()?, name), &accounts)
            }
            Op::Store { name, node, sealed } => {
                store(ctx, (ctx.sender_account()?, name), node, sealed)
            }
            Op::Held { secrets, from } => held(ctx, unnumbered(secrets), from),
            Op::Dropped { secrets } => dropped(ctx, unnumbered(secrets)),
            Op::Ask {
                owner,
                name,
                to,
                why,
            } => ask(ctx, (owner, name), to, why),
            Op::Approve { id } => approve(ctx, id),
            Op::Decline { id } => decline(ctx, id),
            Op::Answer { id, sealed } => answer(ctx, id, sealed),
            Op::Close { id } => close(ctx, id),
            Op::Register => crate::upgrade::open_lane(ctx),
            Op::Unplaced { node, secrets } => unplaced(ctx, node, secrets),
            Op::CarryOn => crate::upgrade::carry_on(ctx),
            Op::HeldValues { values, from } => held(ctx, values, from),
            Op::LostValues { values } => dropped(ctx, values),
            Op::UntakenValues { values } => untaken(ctx, values),
            Op::Unanswerable { id, why } => unanswerable(ctx, id, why),
            Op::Deleted { node, values } => deleted(ctx, node, values),
            Op::Follow { owner, name } => follow(ctx, &(owner, name)),
            Op::Lost { node, .. } => left(ctx, node),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Ref { owner, name } => Reply::Ref(secret(ctx, &(owner, name))?),
            Query::Refs { owner, page } => Reply::Refs(refs(ctx, owner, &page)?),
            Query::Offered { account, page } => Reply::Offered(offered(ctx, account, &page)?),
            Query::OfferedTo { owner, name, page } => {
                Reply::OfferedTo(offered_to(ctx, &(owner, name), &page)?)
            }
            Query::Vault => Reply::Vault(vault(ctx)?),
            Query::Holder { owner, name } => Reply::Holder(holder(ctx, &(owner, name))?),
            Query::HeldBy { node, page } => Reply::HeldBy(held_by(ctx, node, &page)?),
            Query::Ask { id } => Reply::Ask(ask_row(ctx, id)?),
            Query::Asks { owner, page } => Reply::Asks(asks(ctx, owner, &page)?),
            Query::OpenAsks { owner, page } => Reply::Asks(open_asks(ctx, owner, &page)?),
            Query::AsksOf { key, page } => Reply::Asks(asks_of(ctx, key, &page)?),
            Query::Unplaced { page } => Reply::Unplaced(unplaced_holders(ctx, &page)?),
            #[allow(deprecated)]
            Query::Stored { .. } | Query::Waiting { .. } => return Err(invalid(SEALED_ANSWERS)),
            Query::Sealed { node, page } => Reply::Waiting(waiting_for(ctx, node, &page)?),
            Query::Values { node, page } => Reply::Values(values_of(ctx, node, &page)?),
            Query::Deleting { node, page } => Reply::Values(deleting(ctx, node, &page)?),
            Query::Value { owner, name } => Reply::Value(value(ctx, &(owner, name))?),
            Query::Words { change } => Reply::Words(words(ctx, &change.0)?.map(Box::new)),
            Query::Shared { account, page } => Reply::Shared(shared(ctx, account, &page)?),
            Query::MayRead {
                owner,
                name,
                account,
            } => Reply::MayRead(may_read(ctx, &(owner, name), account)?),
        })
    }
}
