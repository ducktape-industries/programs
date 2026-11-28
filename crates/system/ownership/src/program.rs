//! The program: every op and every query, each handed to its rule.

use ::program::schema::{Return, returns};
use ::program::tools::Tools;
use ::program::{Error, ExecCtx, Program, QueryCtx};
use abi::kernel;

use crate::rules::{self, create, edit, relink, retire, set_default, switch, transfer};
use crate::{GroupId, Op, PROGRAM, PolicyId, Query, Reply};

pub struct Ownership;

impl Program for Ownership {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const RETURNS: &'static [Return] = &[
        returns::<PolicyId>("Create"),
        returns::<bool>("Index"),
        returns::<GroupId>("CreateGroup"),
        returns::<PolicyId>("CreateFor"),
    ];

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _: &[u8]) -> Result<(), Error> {
        rules::init(ctx)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::Create { name, write } => create(ctx, name, write),
            Op::Edit {
                policy,
                name,
                write,
            } => edit(ctx, policy, name, write),
            Op::Retire { policy } => retire(ctx, policy),
            Op::Switch { from, to } => switch(ctx, from, to),
            Op::Relink {
                program,
                key,
                policy,
            } => relink(ctx, program, key, policy),
            Op::Transfer { program, key, to } => transfer(ctx, program, key, to),
            Op::SetDefault { scope, policy } => set_default(ctx, scope, policy),
            Op::Adopt { items } => rules::adopt(ctx, items),
            Op::Moved { from_key, to_key } => rules::moved(ctx, from_key, to_key),
            Op::Migrate { height, rows } => rules::migrate(ctx, height, rows),
            Op::Index { limit } => rules::index(ctx, limit),
            Op::CreateGroup {
                name,
                manager,
                members,
            } => rules::create_group(ctx, name, manager, members),
            Op::EditGroup {
                group,
                name,
                manager,
            } => rules::edit_group(ctx, group, name, manager),
            Op::SetMembers { group, add, remove } => rules::set_members(ctx, group, add, remove),
            Op::CreateFor { owner, name, write } => rules::create_for(ctx, owner, name, write),
            Op::Offer { to } => rules::offer(ctx, to),
            Op::Withdraw { to } => rules::withdraw(ctx, to),
            Op::Take { from, keys } => rules::take(ctx, from, keys),
        }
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
            Query::Record { program, key } => Reply::Record(rules::record(ctx, program, key)?),
            Query::Effective { program, key } => {
                Reply::Policy(rules::effective_of(ctx, program, key)?)
            }
            Query::Policy { id } => Reply::Policy(rules::policy_of(ctx, id)?),
            Query::Policies { owner, page } => {
                Reply::Policies(rules::policies(ctx, &owner, &page)?)
            }
            Query::Linked { policy, page } => Reply::Linked(rules::linked(ctx, policy, &page)?),
            Query::Defaults { owner, page } => {
                Reply::Defaults(rules::defaults(ctx, &owner, &page)?)
            }
            Query::Open { owner } => Reply::Open(rules::open(ctx, &owner)?),
            Query::OnlyMe { owner } => Reply::OnlyMe(rules::only_me_of(ctx, &owner)?),
            Query::Group { id } => Reply::Group(rules::group_of(ctx, id)?),
            Query::Members { group, page } => Reply::Members(rules::members(ctx, group, &page)?),
            Query::InGroup { group, account } => {
                Reply::InGroup(rules::in_group(ctx, group, account))
            }
            Query::Admits { policy, account } => {
                Reply::Admits(rules::admits_account(ctx, policy, account)?)
            }
            Query::Revision { policy } => Reply::Revision(rules::revision(ctx, policy)?),
        })
    }
}

#[cfg(feature = "program")]
::program::export!(Ownership);
