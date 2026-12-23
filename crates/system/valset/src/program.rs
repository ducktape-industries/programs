//! The program: every op and every query, each handed to its rule.

use ::program::tools::Tools;
use ::program::{Error, ExecCtx, MessageId, Need, Outcome, Program, QueryCtx};
use abi::{carrier, kernel};

use crate::rules::{
    MEMBERS, account_of, execute, halo_cleared, memberships, motions, query_policy, speaking,
    speaks, validators, voices,
};
use crate::{Membership, Op, PROGRAM, Query, Reply};

pub struct Valset;

impl Program for Valset {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [::program::schema::Table] = crate::kept::TABLES;

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<crate::tools::Ops, Query>()
    }

    fn init(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
        crate::schedule::found(ctx, params)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        execute(ctx, op)
    }

    /// The only message this program sends with a reply wanted is a passed `Role` motion's
    /// op. Its refusal is taken, not passed on: the role's program wrote nothing, and the
    /// motion stays gone from the pending set, so a vote never enacts it again.
    fn reply(_ctx: &ExecCtx, _id: &MessageId, _outcome: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn carrier(ctx: &ExecCtx, act: carrier::Act) -> Result<(), Error> {
        match act {
            carrier::Act::Valset(carrier::valset::Act::Enroll {
                address,
                halo,
                invite,
            }) => execute(
                ctx,
                Op::Enroll {
                    address,
                    halo,
                    invite,
                },
            ),
            carrier::Act::Valset(carrier::valset::Act::Declare { speaks }) => {
                execute(ctx, Op::Declare { speaks })
            }
            other => Err(::program::carrier_unasked(&other)),
        }
    }

    fn carrier_access(_ctx: &QueryCtx, act: &carrier::Act) -> Result<Vec<Need>, Error> {
        match act {
            carrier::Act::Valset(_) => Ok(Vec::new()),
            other => Err(::program::carrier_unasked(other)),
        }
    }

    fn read(ctx: &QueryCtx, read: carrier::Read) -> Result<carrier::Answer, Error> {
        use carrier::valset::{Answer, Read};
        let answer = match read {
            carrier::Read::Valset(Read::Members) => {
                Answer::Members(memberships(ctx)?.iter().map(Membership::member).collect())
            }
            carrier::Read::Valset(Read::Validators) => Answer::Validators(validators(ctx)?),
            carrier::Read::Valset(Read::QueryPolicy) => Answer::QueryPolicy(query_policy(ctx)?),
            carrier::Read::Valset(Read::HaloCleared) => Answer::HaloCleared(halo_cleared(ctx)?),
            carrier::Read::Valset(Read::Speaking) => Answer::Speaking(speaking(ctx)?),
            other => return Err(::program::carrier_unasked(&other)),
        };
        Ok(carrier::Answer::Valset(answer))
    }

    fn kernel_read(ctx: &QueryCtx, read: kernel::Read) -> Result<Vec<u8>, Error> {
        let reply = match read {
            kernel::Read::Validators(kernel::validators::Read::Validators) => {
                kernel::validators::Reply::Validators(validators(ctx)?)
            }
            kernel::Read::Validators(kernel::validators::Read::Members) => {
                kernel::validators::Reply::Members(
                    memberships(ctx)?.iter().map(Membership::member).collect(),
                )
            }
            other => return Err(::program::kernel_unasked(&other)),
        };
        Ok(abi::encode(&reply))
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Validators => Reply::Validators(validators(ctx)?),
            Query::Members => {
                Reply::Members(memberships(ctx)?.iter().map(Membership::member).collect())
            }
            Query::Memberships { page } => {
                Reply::Memberships(MEMBERS.range(ctx, &page)?.map(|(_, membership)| membership))
            }
            Query::Membership { key } => Reply::Membership(MEMBERS.get(ctx, &key)?),
            Query::Motions { page } => motions(ctx, &page, crate::rules::ordinary)?,
            Query::Ballots { page } => {
                let schedule = crate::schedule::Schedule::read(ctx)?;
                let env = ctx.env();
                motions(ctx, &page, |motion| {
                    schedule.permits(&env.chain_id, env.height, motion).is_ok()
                })?
            }
            Query::Voices { key } => {
                let voices = voices(ctx, &validators(ctx)?, &key, || account_of(ctx, &key))?;
                Reply::Voices(voices)
            }
            Query::QueryPolicy => Reply::QueryPolicy(query_policy(ctx)?),
            Query::HaloCleared => Reply::HaloCleared(halo_cleared(ctx)?),
            Query::ProtocolStart => Reply::ProtocolStart(crate::protocol::START.get(ctx)?),
            Query::Upgrades { page } => Reply::Upgrades(
                crate::protocol::CHANGES
                    .range(ctx, &page)?
                    .map(|(_, adoption)| adoption),
            ),
            Query::Speaks { key } => Reply::Speaks(speaks(ctx, &key)?),
            Query::ProtocolAt { height } => {
                Reply::ProtocolAt(crate::schedule::in_force(ctx, height)?)
            }
            Query::Core { version } => Reply::Core(crate::protocol::CORES.get(ctx, &version)?),
            Query::Web => Reply::Web(crate::web::WEB.get(ctx)?),
        })
    }
}
