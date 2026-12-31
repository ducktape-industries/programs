//! A second program in the role `identity`, for tests: one row holds a list of every account ever made,
//! with each key it ever had. It leaves out seven features of the role, so what a caller does without them
//! is seen on a program that has none, and shares nothing with the identity program but the role.
mod answers;
mod asked;
mod roll;
mod rules;
#[cfg(test)]
mod tests;

use abi::{carrier, kernel};
pub use asked::{Op, Query};
use identity_role::{Change, Reply};
use program::tools::Tools;
use program::{Error, ExecCtx, LeftOut, MessageId, Outcome, Program, QueryCtx};

pub struct Roll;

impl Program for Roll {
    const NAME: &'static str = "roll";
    const FILLS: &'static [&'static str] = &[abi::role::IDENTITY];
    const ASKS: program::implements::Traits = program::asks!();
    const IMPLEMENTS: Option<program::implements::Implements> =
        Some(program::implements!(Roll: followed_trait));
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [program::schema::Table] = roll::TABLES;
    const LEAVES_OUT: &'static [LeftOut] = &[
        LeftOut::of::<identity_role::Contract>("codes"),
        LeftOut::of::<identity_role::Contract>("recovery-words"),
        LeftOut::of::<identity_role::Contract>("invites"),
        LeftOut::of::<identity_role::Contract>("acting-for"),
        LeftOut::of::<identity_role::Contract>("guards"),
        LeftOut::of::<identity_role::Contract>("ephemeral-keys"),
        LeftOut::of::<identity_role::Contract>("computers"),
    ];

    fn anyone() -> program::schema::Anyone {
        program::schema::Anyone {
            queries: &["OfKey", "Generation", "ReadsAs"],
            rows: Vec::new(),
        }
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::Create { name, scheme } => rules::create(ctx, name, scheme),
            Op::MakeAgent {
                name,
                manager,
                changes,
            } => rules::make_agent(ctx, name, manager, changes),
            Op::AddKey {
                scheme,
                label,
                consent,
            } => rules::add_key(ctx, scheme, label, consent),
            Op::RemoveKey { account, key } => rules::remove_key(ctx, account, &key),
            Op::AddReaderKey {
                account,
                scheme,
                key,
                label,
            } => rules::add_reader_key(ctx, account, scheme, key, label),
            Op::SetName { account, name } => {
                rules::set_account(ctx, account, vec![Change::Name(name)])
            }
            Op::SetAccount { account, changes } => rules::set_account(ctx, account, changes),
            Op::Pause { account, paused } => match paused {
                true => rules::pause(ctx, account),
                false => rules::resume(ctx, account),
            },
            Op::RevokeMany { accounts } => rules::revoke(ctx, accounts),
            Op::Block { account, blocked } => rules::block(ctx, account, blocked),
            Op::Crossed {
                link,
                account,
                card,
                pictured,
            } => rules::crossed(ctx, link, account, card, pictured),
        }
    }

    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        rules::renamed(ctx, from, to)
    }

    fn kernel(ctx: &ExecCtx, ask: kernel::Ask) -> Result<(), Error> {
        match ask {
            kernel::Ask::Identity(told) => rules::told(ctx, told),
            other => Err(program::kernel_unasked(&other)),
        }
    }

    fn kernel_read(ctx: &QueryCtx, read: kernel::Read) -> Result<Vec<u8>, Error> {
        match read {
            kernel::Read::Identity(read) => Ok(abi::encode(&answers::the_kernel(ctx, read)?)),
            other => Err(program::kernel_unasked(&other)),
        }
    }

    fn read(ctx: &QueryCtx, read: carrier::Read) -> Result<carrier::Answer, Error> {
        match read {
            carrier::Read::Identity(read) => {
                Ok(carrier::Answer::Identity(answers::a_node(ctx, read)?))
            }
            other => Err(program::carrier_unasked(&other)),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        answers::whoever_asks(ctx, query)
    }
}
