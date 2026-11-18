//! The program: one match over every op and one over every query, each handed to its rule.
use ::program::schema::Return;
use ::program::tools::{Described, Tools};
use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};

use crate::rules::{
    create, offer, offered, offered_to, refs, relabel, remove, secret, set_access, withdraw,
};
use crate::{Op, PROGRAM, Query, Reply};

pub struct Secrets;

impl Program for Secrets {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const RETURNS: &'static [Return] = <Op as Described>::RETURNS;
    const TABLES: &'static [::program::schema::Table] = crate::state::TABLES;

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(_ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn reply(_ctx: &ExecCtx, _id: &MessageId, _outcome: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        let owner = ctx.sender_account()?;
        match op {
            Op::Create {
                name,
                kind,
                label,
                access,
            } => create(ctx, (owner, name), kind, label, access),
            Op::SetAccess { name, access } => set_access(ctx, (owner, name), access),
            Op::Relabel { name, label } => relabel(ctx, (owner, name), label),
            Op::Remove { name } => remove(ctx, (owner, name)),
            Op::Offer { name, accounts } => offer(ctx, (owner, name), &accounts),
            Op::Withdraw { name, accounts } => withdraw(ctx, (owner, name), &accounts),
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
        })
    }
}

#[cfg(feature = "program")]
::program::export!(Secrets);
