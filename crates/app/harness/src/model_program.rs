//! Which program answers a provider: the one harness's params name for it, else the one that fills
//! the `model` role. A conversation's latest call is followed, heard and withdrawn where it was
//! asked, whatever the params say since. The agent a question is for asks it itself, so a program may
//! answer some agents alone.
use ::program::within::{Sealed, ask_of, filled_by, filler};
use ::program::{
    AccountNumber, Ctx, Error, ExecCtx, ProgramId, QueryCtx, decoded, unexpected_reply,
};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use model_trait::{Answering, Capability, Feed, Op, Query, Reply, Request};
use pending_trait::Delivery;
use store::Map;

pub(crate) const ELSEWHERE: Map<u64, ProgramId> = Map::new("asked-elsewhere/");

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Params {
    pub answered_by: Vec<(String, ProgramId)>,
}

fn params(ctx: &QueryCtx) -> Result<Params, Error> {
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let me = ctx.env().program.clone();
    let asked = programs_contract::Query::Program(me.clone());
    match ctx.query(programs.clone(), &asked)? {
        programs_contract::Reply::Program {
            entry: Some(entry), ..
        } if !entry.params.is_empty() => decoded(&me, "Params", &entry.params),
        programs_contract::Reply::Program { .. } => Ok(Params::default()),
        other => Err(unexpected_reply(&programs, "Program", &other)),
    }
}

pub(crate) fn of(ctx: &QueryCtx, provider: &str) -> Result<ProgramId, Error> {
    let mut named = params(ctx)?.answered_by.into_iter();
    match named.find(|(named, _)| named == provider) {
        Some((_, program)) => Ok(program),
        None => filler::<Op>(ctx),
    }
}

pub(crate) fn of_conversation(ctx: &QueryCtx, id: u64) -> Result<Option<ProgramId>, Error> {
    let elsewhere = ELSEWHERE.get(ctx, &id)?;
    Ok(elsewhere.or_else(|| filled_by::<Op>(ctx)))
}

pub(crate) fn asks(ctx: &ExecCtx, id: u64, program: &ProgramId) {
    if filled_by::<Op>(ctx).as_ref() != Some(program) {
        ELSEWHERE.put(ctx, &id, program);
    } else if ELSEWHERE.has(ctx, &id) {
        ELSEWHERE.remove(ctx, &id);
    }
}

pub(crate) async fn asked(
    ctx: &Ctx,
    agent: AccountNumber,
    program: ProgramId,
    request: Request,
) -> Result<Vec<u8>, Error> {
    let op = Sealed::of::<Op>(&Op::Request(request)).bytes();
    match crate::agents::running(ctx, agent)? {
        Some(_) => ctx.call_raw_as(agent, program, op).await,
        None => ctx.call_raw(program, op).await,
    }
}

pub(crate) fn answering(
    ctx: &QueryCtx,
    provider: &str,
    needs: Option<Capability>,
) -> Result<Answering, Error> {
    let asked = Query::Answering {
        provider: provider.to_owned(),
        needs,
    };
    let program = of(ctx, provider)?;
    match ask_of::<Op>(ctx, program.clone(), &asked)? {
        Reply::Answering(answering) => Ok(answering),
        other => Err(unexpected_reply(&program, "Answering", &other)),
    }
}

pub(crate) fn waits(ctx: &QueryCtx, id: u64, delivery: Delivery) -> Result<bool, Error> {
    let Some(program) = of_conversation(ctx, id)? else {
        return Ok(false);
    };
    match ask_of::<Op>(ctx, program.clone(), &Query::Waits { delivery })? {
        Reply::Waits(waits) => Ok(waits),
        other => Err(unexpected_reply(&program, "Waits", &other)),
    }
}

pub(crate) fn feed(ctx: &QueryCtx, id: u64, delivery: Delivery) -> Result<Option<Feed>, Error> {
    let Some(program) = of_conversation(ctx, id)? else {
        return Ok(None);
    };
    match ask_of::<Op>(ctx, program.clone(), &Query::Feed { delivery })? {
        Reply::Feed(feed) => Ok(feed),
        other => Err(unexpected_reply(&program, "Feed", &other)),
    }
}
