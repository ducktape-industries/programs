//! The program: every op and every query, each handed to its rule.

use ::program::schema::Anyone;
use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, MessageId, Need, Outcome, Program, QueryCtx};
use abi::{carrier, kernel};

use crate::notices::tell;
use crate::rules::{
    MEMBERS, Moving, RUNS, answered, ballots, carry, decision, door_open, epoch_opened,
    epoch_validators, execute, halo_cleared, lapse, member_cap, memberships, motions,
    preparation_memory, query_policy, runs, settings, speaking, speaks, validators, voices,
    waiting,
};
use crate::voters::account_of;
use crate::{Membership, NextPreparationMemory, Op, Open, PROGRAM, Query, Reply, Running};

pub struct Valset;

impl Program for Valset {
    const NAME: &'static str = PROGRAM;
    const IMPLEMENTS: Option<::program::implements::Implements> = Some(::program::implements!(
        Valset: ahead_trait, confirming_trait, notifier_trait, followed_trait, subscriber_trait
    ));
    const FILLS: &'static [&'static str] = &[::program::abi::role::VALIDATORS];
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = crate::tools::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [::program::schema::Table] = crate::kept::TABLES;
    const WALKS: &'static [&'static str] =
        &moves::names::<{ crate::upgrade::MOVES.len() }>(crate::upgrade::MOVES);

    fn anyone() -> Anyone {
        Anyone {
            queries: &["Validators", "QueryPolicy", "Door"],
            rows: Vec::new(),
        }
    }

    const ASKS: ::program::implements::Traits = ::program::asks!();

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<crate::tools::Ops, Query>()
    }

    fn init(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, crate::upgrade::MOVES);
        crate::schedule::found(ctx, params)
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.ctx();
        moves::upgraded(ctx, crate::upgrade::MOVES, upgrade.from)?;
        moves::land(ctx, &[], &Op::CarryOn, crate::upgrade::carry_on)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        execute(ctx, op)
    }

    fn reply(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
        answered(ctx, id.seq, outcome)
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
            carrier::Act::Valset(carrier::valset::Act::Runs(told)) => runs(ctx, told),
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
            carrier::Read::Valset(Read::Runs { key }) => Answer::Runs(RUNS.get(ctx, &key)?),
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
            kernel::Read::Validators(kernel::validators::Read::Settings) => {
                kernel::validators::Reply::Settings(settings(ctx)?)
            }
            other => return Err(::program::kernel_unasked(&other)),
        };
        Ok(abi::encode(&reply))
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Validators => Reply::Validators(validators(ctx)?),
            Query::EpochValidators => Reply::EpochValidators(epoch_validators(ctx)?),
            Query::Members => {
                Reply::Members(memberships(ctx)?.iter().map(Membership::member).collect())
            }
            Query::Memberships { page } => {
                Reply::Memberships(MEMBERS.range(ctx, &page)?.map(|(_, membership)| membership))
            }
            Query::Membership { key } => Reply::Membership(MEMBERS.get(ctx, &key)?),
            Query::Motions { page } => {
                let (needed, page) =
                    waiting(ctx, &page, |record, voters, _| motions(record, voters))?;
                Reply::Motions { needed, page }
            }
            Query::Ballots { page } => {
                let (needed, page) =
                    waiting(ctx, &page, |record, voters, _| ballots(record, voters))?;
                Reply::Motions { needed, page }
            }
            Query::Waiting { page } => {
                let (needed, page) = waiting(ctx, &page, crate::rules::waits)?;
                Reply::Waiting { needed, page }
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
            Query::Decision { motion } => Reply::Decision(decision(ctx, &motion)?),
            Query::Limits => {
                let (now, next) = crate::whole::limits(ctx)?;
                Reply::Limits { now, next }
            }
            Query::Running { page } => Reply::Running(
                RUNS.range(ctx, &page)?
                    .map(|(key, runs)| Running { key, runs }),
            ),
            Query::Decisions => Reply::Decisions(crate::schedule::decisions(ctx)?),
            Query::MemberCap => {
                let members = member_cap(ctx)?;
                Reply::MemberCap { members }
            }
            Query::BlockTime => {
                let (now, next) = crate::whole::block_time(ctx)?;
                Reply::BlockTime { now, next }
            }
            Query::PreparationMemory => {
                let Moving { now, next } = preparation_memory(ctx)?;
                let now = now.unwrap_or(kernel::validators::PREPARATION_BYTES);
                let next = next.and_then(|(bytes, from)| {
                    bytes.map(|bytes| NextPreparationMemory { bytes, from })
                });
                Reply::PreparationMemory { now, next }
            }
            Query::Turns => Reply::Turns(
                crate::protocol::TURNS
                    .get(ctx)?
                    .map(|turns| Open::of(&turns)),
            ),
            Query::Core { version } => Reply::Core(crate::protocol::CORES.get(ctx, &version)?),
            Query::Web => Reply::Web(crate::web::WEB.get(ctx)?),
            Query::Door => Reply::Door {
                open: door_open(ctx)?,
            },
            Query::Asked { page } => Reply::Asked(
                crate::asked::ASKED
                    .range(ctx, &page)?
                    .map(|(_, asked)| Open::of(&asked)),
            ),
            Query::Passed { vote } => {
                Reply::Passed(crate::passed::passed(ctx, &vote)?.map(Box::new))
            }
            Query::AllPassed { page } => Reply::AllPassed(crate::passed::all(ctx, &page)?),
            Query::RulesAsked => {
                Reply::RulesAsked(crate::asked::rules_asked(ctx)?.map(|asked| Open::of(&asked)))
            }
            Query::Seating { key } => {
                let seating = crate::seating::seating(ctx, &key)?;
                Reply::Seating(seating.map(|seating| Open::of(&seating)))
            }
            Query::Computers { of, page } => {
                Reply::Computers(crate::whole::computers(ctx, &of, &page)?)
            }
            Query::Voters => Reply::Voters(crate::whole::voters(ctx)?),
            Query::Votes { of, page } => {
                let (needed, page) = crate::whole::votes(ctx, &of, &page)?;
                Reply::Votes { needed, page }
            }
            Query::Settings { at_height } => {
                Reply::Settings(Open::of(&crate::whole::settings(ctx, at_height)?))
            }
            Query::Candidates => Reply::Candidates(Open::of(&crate::seating::candidates(ctx)?)),
            Query::Words { change } => {
                notifier_trait::for_the_seat(ctx)?;
                Reply::Words(crate::notices::words(ctx, &change.0)?.map(Box::new))
            }
            Query::LinkEnds(ask) => Reply::LinkEnds(::store::ends::answer(ctx, ask, |path| {
                Ok(crate::announced::end(path))
            })?),
            Query::LinkPreviews(ask) => {
                Reply::LinkPreviews(::store::labels::answer(ctx, ask, |path| {
                    crate::links::label(ctx, path)
                })?)
            }
            Query::LinkStandings(ask) => {
                Reply::LinkStandings(::store::standings::answer(ctx, ask, |path| {
                    crate::links::standing(ctx, path)
                })?)
            }
        })
    }
}

impl Awaiting for Valset {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        let from_itself = ctx.sent_by_program(&ctx.env().program)?;
        match op {
            Op::Carry { role, op } if from_itself => carry(&ctx, role, op).await,
            Op::Lapse if from_itself => lapse(&ctx),
            Op::Tell if from_itself => tell(&ctx),
            Op::TellAsked { after } if from_itself => crate::asked::tell(&ctx, after),
            Op::ReplaceAsked {
                motion,
                since,
                after,
            } if from_itself => crate::asked::replace_next(&ctx, &motion, since, after),
            Op::CarryTogether(parts) if from_itself => crate::together::carry(&ctx, parts).await,
            Op::CastEntrusted { motion, by } if from_itself => {
                crate::entrusted::cast(&ctx, motion, by).await
            }
            Op::CastRefused { motion, .. } if from_itself => {
                crate::asked::ask_the_rest(&ctx, &motion)
            }
            Op::Begun if from_itself => crate::announced::begun(&ctx),
            Op::EpochOpened if from_itself => epoch_opened(&ctx),
            Op::TellPassed { vote } if from_itself => crate::passed::tell(&ctx, &vote),
            Op::TellAskers { vote } if from_itself => crate::askers::tell(&ctx, &vote),
            Op::TellEnded { after } if from_itself => crate::ended::tell(&ctx, after),
            Op::EndedTold { height } if from_itself => crate::ended::told(&ctx, height),
            op => execute(&ctx, op),
        }
    }
}
