//! Which program answers a provider: the one harness's params name for it, else the one of that very
//! name where a provider is written as a program is, `<owner>/<name>`, else the one that fills the
//! `model` role. A conversation's latest call is followed, heard and withdrawn where it was
//! asked, whatever the params say since. The agent a question is for asks it itself, so a program may
//! answer some agents alone.
use ::program::within::{Sealed, ask_of, filled_by, filler};
use ::program::{
    AccountNumber, Ctx, Error, ExecCtx, ProgramId, QueryCtx, code, decoded, unexpected_reply,
};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use harness_contract::config::names_a_program;
use model_trait::{Answering, Capability, Feed, Op, Query, Reply, Request, Returned, Turns};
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
    if let Some((_, program)) = named.find(|(named, _)| named == provider) {
        return Ok(program);
    }
    let is_a_program = names_a_program(provider) && ctx.code_of(provider)?.is_some();
    match is_a_program {
        true => ctx.runs_as(provider),
        false => filler::<Op>(ctx),
    }
}

pub(crate) fn of_conversation(ctx: &QueryCtx, id: u64) -> Result<Option<ProgramId>, Error> {
    let elsewhere = ELSEWHERE.get(ctx, &id)?;
    Ok(elsewhere.or_else(|| with_accounts(ctx)))
}

/// The one program that asks a provider by an account of the network.
pub(crate) fn with_accounts(ctx: &QueryCtx) -> Option<ProgramId> {
    filled_by::<Op>(ctx)
}

pub(crate) fn is_by_an_account(ctx: &QueryCtx, id: u64) -> bool {
    !ELSEWHERE.has(ctx, &id)
}

pub(crate) fn asks(ctx: &ExecCtx, id: u64, program: &ProgramId) {
    if with_accounts(ctx).as_ref() != Some(program) {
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
    sent(ctx, agent, program, &Op::Request(request)).await
}

async fn sent(
    ctx: &Ctx,
    agent: AccountNumber,
    program: ProgramId,
    op: &Op,
) -> Result<Vec<u8>, Error> {
    let op = Sealed::of::<Op>(op).bytes();
    match crate::agents::running(ctx, agent)? {
        Some(_) => ctx.call_raw_as(agent, program, op).await,
        None => ctx.call_raw(program, op).await,
    }
}

/// Refused where the turn that made the call goes on without its result.
pub(crate) async fn returned(
    ctx: &Ctx,
    id: u64,
    agent: AccountNumber,
    returned: Returned,
) -> Result<(), Error> {
    let program = match of_conversation(ctx, id)? {
        Some(program) => program,
        None => filler::<Op>(ctx)?,
    };
    sent(ctx, agent, program, &Op::Returned(returned))
        .await
        .map(drop)
}

/// A program built before it was asked answers reply by reply.
pub(crate) fn turns(
    ctx: &QueryCtx,
    provider: &str,
    agent: AccountNumber,
    talk: String,
) -> Result<Turns, Error> {
    let program = of(ctx, provider)?;
    let asked = Query::Turns {
        provider: provider.to_owned(),
        agent,
        talk,
    };
    match ask_of::<Op>(ctx, program.clone(), &asked) {
        Ok(Reply::Turns(turns)) => Ok(turns),
        Ok(other) => Err(unexpected_reply(&program, "Turns", &other)),
        Err(error) if error.code == code::UNSUPPORTED => Ok(Turns::Replies),
        Err(error) => Err(error),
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
    match ask_of::<Op>(ctx, program.clone(), &asked) {
        Ok(Reply::Answering(answering)) => Ok(answering),
        Ok(other) => Err(unexpected_reply(&program, "Answering", &other)),
        Err(error) if error.code == code::UNSUPPORTED => Ok(Answering::Never),
        Err(error) => Err(error),
    }
}

/// How long a provider holds a conversation it was sent. None where nobody here knows, as with a
/// program built before it was asked.
pub(crate) fn remembers(ctx: &QueryCtx, provider: &str) -> Result<Option<u64>, Error> {
    let program = of(ctx, provider)?;
    let provider = provider.to_owned();
    match ask_of::<Op>(ctx, program.clone(), &Query::Provider { provider }) {
        Ok(Reply::Provider(known)) => {
            let known = known.and_then(|known| known.read());
            Ok(known.and_then(|known| known.remembers))
        }
        Ok(other) => Err(unexpected_reply(&program, "Provider", &other)),
        Err(error) if error.code == code::UNSUPPORTED => Ok(None),
        Err(error) => Err(error),
    }
}

/// The provider asked for what is needed where nobody named one.
pub(crate) fn choice(
    ctx: &QueryCtx,
    needs: Capability,
    asker: AccountNumber,
) -> Result<Option<String>, Error> {
    let program = filler::<Op>(ctx)?;
    let (needs, asker) = (Some(needs), Some(asker));
    match ask_of::<Op>(ctx, program.clone(), &Query::Choice { needs, asker })? {
        Reply::Choice(provider) => Ok(provider),
        other => Err(unexpected_reply(&program, "Choice", &other)),
    }
}

/// The model a provider draws with, of those it offers, or why it draws with none.
pub(crate) fn draws(
    ctx: &QueryCtx,
    provider: &str,
    offered: Vec<Vec<u8>>,
    asked: Option<String>,
) -> Result<Result<String, String>, Error> {
    let program = of(ctx, provider)?;
    let provider = provider.to_owned();
    let query = Query::Draws {
        provider,
        offered,
        asked,
    };
    match ask_of::<Op>(ctx, program.clone(), &query)? {
        Reply::Draws(model) => Ok(model),
        other => Err(unexpected_reply(&program, "Draws", &other)),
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

pub(crate) fn waiting(
    ctx: &QueryCtx,
    program: &ProgramId,
    asked: Vec<(u64, Delivery)>,
) -> Result<Vec<Delivery>, Error> {
    let deliveries = asked.iter().map(|(_, delivery)| delivery.clone());
    let deliveries = deliveries.collect();
    match ask_of::<Op>(ctx, program.clone(), &Query::Waiting { deliveries }) {
        Ok(Reply::Waiting(waiting)) => Ok(waiting),
        Ok(other) => Err(unexpected_reply(program, "Waiting", &other)),
        Err(refused) if refused.code == code::UNSUPPORTED => waiting_one_by_one(ctx, asked),
        Err(refused) => Err(refused),
    }
}

fn waiting_one_by_one(ctx: &QueryCtx, asked: Vec<(u64, Delivery)>) -> Result<Vec<Delivery>, Error> {
    let mut waiting = Vec::new();
    for (id, delivery) in asked {
        if waits(ctx, id, delivery.clone())? {
            waiting.push(delivery);
        }
    }
    Ok(waiting)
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
