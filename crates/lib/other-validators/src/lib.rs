//! A second program in the role `validators`, for tests: a council whose seats change only as an epoch
//! opens, worked out from the height with nothing booked, and that passes a motion by more than half of
//! them. It keeps one row a motion, open or passed, takes an op it sent as done once it is answered, and
//! shares nothing with the valset program but the role.
mod answers;
mod motions;
mod seats;
#[cfg(test)]
mod tests;

use abi::{carrier, kernel};
use program::schema::Table;
use program::tools::Tools;
use program::{
    Error, ExecCtx, MessageId, Need, Origin, Outcome, Program, QueryCtx, decoded, unauthorized,
};
use validators_role::protocol::START;
use validators_role::web::WEB;
use validators_role::{Op, Query, Reply};

pub struct Council;

/// The node's key that signed.
fn node(ctx: &QueryCtx) -> Result<Vec<u8>, Error> {
    match &ctx.env().origin {
        Origin::Signed(key) => Ok(key.clone()),
        _ => Err(unauthorized("a computer sends this, signed by its node")),
    }
}

impl Program for Council {
    const NAME: &'static str = "council";
    const FILLS: &'static [&'static str] = &[abi::role::VALIDATORS];
    const ASKS: program::implements::Traits = program::asks!();
    const IMPLEMENTS: Option<program::implements::Implements> =
        Some(program::implements!(Council: followed_trait));
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [Table] = &[
        seats::MEMBERS.table(),
        seats::SEATS.table(),
        seats::RUNS_BY.table(),
        seats::SPENT.table(),
        motions::VOTES.table(),
        motions::PASSED.table(),
        motions::SENT.table(),
        START.table(),
        WEB.table(),
    ];

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
        seats::found(ctx, decoded(Self::NAME, "Genesis", params)?)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::Leave => seats::leave(ctx, &node(ctx)?),
            Op::Vote(motion) => motions::vote(ctx, motion, None),
            Op::SetHalo { halo } => seats::reached_at(ctx, &node(ctx)?, Some(halo)),
            Op::ClearHalo => seats::reached_at(ctx, &node(ctx)?, None),
            Op::WithdrawInvite { nonce } => seats::withdraw_invite(ctx, node(ctx)?, nonce),
            Op::Unvote(motion) => motions::unvote(ctx, &motion),
            Op::VoteSince { motion, since } => motions::vote(ctx, motion, Some(since)),
            Op::Propose { motion, note, .. } => motions::ask(ctx, motion, note),
            Op::TakenOut { key } => seats::taken_out(ctx, &key),
        }
    }

    fn reply(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
        motions::answered(ctx, id.seq, outcome)
    }

    fn carrier(ctx: &ExecCtx, act: carrier::Act) -> Result<(), Error> {
        use carrier::valset::Act;
        match act {
            carrier::Act::Valset(Act::Enroll {
                address,
                halo,
                invite,
            }) => seats::enroll(ctx, node(ctx)?, address, halo, invite),
            carrier::Act::Valset(Act::Declare { speaks }) => {
                seats::declare(ctx, &node(ctx)?, speaks)
            }
            carrier::Act::Valset(Act::Runs(told)) => seats::runs(ctx, &node(ctx)?, told),
            other => Err(program::carrier_unasked(&other)),
        }
    }

    fn carrier_access(_: &QueryCtx, act: &carrier::Act) -> Result<Vec<Need>, Error> {
        match act {
            carrier::Act::Valset(_) => Ok(Vec::new()),
            other => Err(program::carrier_unasked(other)),
        }
    }

    fn read(ctx: &QueryCtx, read: carrier::Read) -> Result<carrier::Answer, Error> {
        match read {
            carrier::Read::Valset(read) => answers::a_node(ctx, read).map(carrier::Answer::Valset),
            other => Err(program::carrier_unasked(&other)),
        }
    }

    fn kernel_read(ctx: &QueryCtx, read: kernel::Read) -> Result<Vec<u8>, Error> {
        match read {
            kernel::Read::Validators(read) => Ok(abi::encode(&answers::the_kernel(ctx, read)?)),
            other => Err(program::kernel_unasked(&other)),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        answers::whoever_asks(ctx, query)
    }
}
