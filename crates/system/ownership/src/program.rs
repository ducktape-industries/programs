//! The program: every op and every query, each handed to its rule with every program it names read
//! as the id that program runs under now.

use ::program::tools::Tools;
use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};
use abi::kernel;
use abi::open::Open;

use crate::rules::{
    self, adopted_now, create, edit, id_now, parties_now, party_now, relink, retire, scope_now,
    set_default, switch, transfer, writers_now,
};
use crate::tables::{OWNERS, TABLES};
use crate::{Amended, Letting, Op, PROGRAM, Query, Reply};

pub struct Ownership;

impl Program for Ownership {
    const NAME: &'static str = PROGRAM;
    const FILLS: &'static [&'static str] = &[::program::abi::role::OWNERSHIP];
    const ASKS: ::program::implements::Traits = ::program::asks!();
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [::program::schema::Table] = TABLES;
    const WALKS: &'static [&'static str] =
        &moves::names::<{ crate::upgrade::MOVES.len() }>(crate::upgrade::MOVES);

    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Ownership: confirming_trait, deeds_trait, followed_trait));

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, crate::upgrade::MOVES);
        Ok(())
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.may_wait();
        moves::upgraded(ctx, crate::upgrade::MOVES, upgrade.from)?;
        moves::land(ctx, &[], &Op::CarryOn, crate::upgrade::carry_on)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        if ownership_contract::counts(&op) {
            identity_role::by_guard(ctx)?;
        }
        match op {
            Op::Create { name, write } => create(ctx, name, writers_now(ctx, write)?),
            Op::Edit {
                policy,
                name,
                write,
            } => edit(ctx, policy, name, writers_now(ctx, write)?),
            Op::Amend {
                policy,
                name,
                add,
                remove,
            } => {
                let (add, remove) = (parties_now(ctx, add)?, parties_now(ctx, remove)?);
                rules::amend(ctx, policy, name, &add, &remove)
            }
            Op::Regrant {
                policy,
                name,
                to,
                add,
                remove,
            } => {
                let (add, remove) = (parties_now(ctx, add)?, parties_now(ctx, remove)?);
                rules::regrant(ctx, policy, name, to, &add, &remove)
            }
            Op::AmendItem {
                program,
                key,
                name,
                add,
                remove,
                like,
            } => {
                let at = (id_now(ctx, &program)?, key);
                let (add, remove) = (parties_now(ctx, add)?, parties_now(ctx, remove)?);
                rules::amend_item(ctx, at, name, &add, &remove, like)
            }
            Op::SetItem {
                program,
                key,
                name,
                write,
                like,
            } => {
                let at = (id_now(ctx, &program)?, key);
                rules::set_item(ctx, at, name, writers_now(ctx, write)?, like)
            }
            Op::LetWrite {
                program,
                key,
                name,
                to: Letting::Amended { add, remove },
                like,
            } => {
                let at = (id_now(ctx, &program)?, key);
                let (add, remove) = (parties_now(ctx, add)?, parties_now(ctx, remove)?);
                rules::amend_item(ctx, at, name, &add, &remove, like)
            }
            Op::LetWrite {
                program,
                key,
                name,
                to: Letting::Whole(write),
                like,
            } => {
                let at = (id_now(ctx, &program)?, key);
                rules::set_item(ctx, at, name, writers_now(ctx, write)?, like)?;
                let not_listed = Vec::new();
                ctx.set_return_data(abi::encode(&Amended { not_listed }));
                Ok(())
            }
            Op::Retire { policy } => retire(ctx, policy),
            Op::Switch { from, to } => switch(ctx, from, to),
            Op::Relink {
                program,
                key,
                policy,
            } => relink(ctx, id_now(ctx, &program)?, key, policy),
            Op::Transfer { program, key, to } => {
                transfer(ctx, id_now(ctx, &program)?, key, party_now(ctx, to)?)
            }
            Op::SetDefault { scope, policy } => set_default(ctx, scope_now(ctx, scope)?, policy),
            Op::Adopt { items } => rules::adopt(ctx, adopted_now(ctx, items)?),
            Op::Moved { from_key, to_key } => rules::moved(ctx, from_key, to_key),
            Op::Record { items } => rules::record_whose(ctx, items),
            Op::CarryOn => crate::upgrade::carry_on(ctx),
            Op::CreateGroup {
                name,
                manager,
                members,
            } => rules::create_group(ctx, name, party_now(ctx, manager)?, members),
            Op::EditGroup {
                group,
                name,
                manager,
            } => rules::amend_group(ctx, group, Some(name), Some(party_now(ctx, manager)?)),
            Op::AmendGroup {
                group,
                name,
                manager,
            } => {
                let manager = manager.map(|manager| party_now(ctx, manager)).transpose()?;
                rules::amend_group(ctx, group, name, manager)
            }
            Op::SetMembers { group, add, remove } => rules::set_members(ctx, group, add, remove),
            Op::CreateFor { owner, name, write } => {
                let owner = party_now(ctx, owner)?;
                rules::create_for(ctx, owner, name, writers_now(ctx, write)?)
            }
            Op::Offer { to } => rules::offer(ctx, id_now(ctx, &to)?),
            Op::Withdraw { to } => rules::withdraw(ctx, id_now(ctx, &to)?),
            Op::Take { from, keys } => rules::take(ctx, id_now(ctx, &from)?, keys),
            Op::Watch { deliver } => rules::watch(ctx, deliver),
            Op::NameOwners { group } => rules::name_owners(ctx, group),
        }
    }

    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        crate::rules::renamed(ctx, from, to)
    }

    fn kernel(ctx: &ExecCtx, ask: kernel::Ask) -> Result<(), Error> {
        match ask {
            kernel::Ask::Ownership(kernel::ownership::Ask::Guard(guard)) => {
                rules::guard(ctx, guard)
            }
            other => Err(::program::kernel_unasked(&other)),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Record { program, key } => {
                Reply::Record(rules::record(ctx, id_now(ctx, &program)?, key)?)
            }
            Query::Effective { program, key } => {
                Reply::Policy(rules::effective_of(ctx, id_now(ctx, &program)?, key)?)
            }
            Query::Policy { id } => Reply::Policy(rules::policy_of(ctx, id)?),
            Query::Policies { owner, page } => {
                Reply::Policies(rules::policies(ctx, &party_now(ctx, owner)?, &page)?)
            }
            Query::SwitchedInto { policy, page } => {
                Reply::SwitchedInto(rules::switched_into(ctx, policy, &page)?)
            }
            Query::Groups { page } => Reply::Groups(rules::groups(ctx, &page)?),
            Query::Linked { policy, page } => Reply::Linked(rules::linked(ctx, policy, &page)?),
            Query::Defaults { owner, page } => {
                Reply::Defaults(rules::defaults(ctx, &party_now(ctx, owner)?, &page)?)
            }
            Query::Open { owner } => Reply::Open(rules::open(ctx, &party_now(ctx, owner)?)?),
            Query::OnlyMe { owner } => {
                Reply::OnlyMe(rules::only_me_of(ctx, &party_now(ctx, owner)?)?)
            }
            Query::Group { id } => Reply::Group(rules::group_of(ctx, id)?),
            Query::Members { group, page } => Reply::Members(rules::members(ctx, group, &page)?),
            Query::InGroup { group, account } => {
                Reply::InGroup(rules::in_group(ctx, group, account))
            }
            Query::Admits { policy, account } => {
                Reply::Admits(rules::admits_account(ctx, policy, account)?)
            }
            Query::Revision { policy } => Reply::Revision(rules::revision(ctx, policy)?),
            Query::Watching { program } => {
                Reply::Watching(rules::watching(ctx, &id_now(ctx, &program)?)?)
            }
            Query::Owners => Reply::Owners(OWNERS.get(ctx)?),
            Query::LinkPreviews(ask) => {
                Reply::LinkPreviews(::store::labels::answer(ctx, ask, |path| {
                    crate::links::label(ctx, path)
                })?)
            }
            Query::Rule { of, lets } => {
                Reply::Rule(rules::rule(ctx, of, lets)?.as_ref().map(Open::of))
            }
            Query::GroupWith { of, members } => {
                Reply::GroupWith(rules::group_with(ctx, of, members)?.as_ref().map(Open::of))
            }
        })
    }
}
