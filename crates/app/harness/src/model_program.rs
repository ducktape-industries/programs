//! Which program takes the turns of an agent whose settings name a provider: one that answers by the
//! `harness-provider` trait and runs under that name, or the one it says it works through, as an adapter
//! does. A name no program runs under is a word that the program in the role knows, such as `anthropic`.
//! A conversation's latest call is followed, heard and withdrawn where it was asked, whatever its settings
//! say since. The agent a question is for asks it itself, so a program may answer some agents alone.
use ::program::within::{Sealed, ask_of, filled_by, filler};
use ::program::{AccountNumber, Ctx, Error, ExecCtx, ProgramId, QueryCtx, code, unexpected_reply};
use abi::open::Open;
use harness_provider_trait::{
    Answering, Capability, Feed, Op, Provider, Query, Reads, Reply, Request, Turns, in_the_role,
    through,
};
use pending_trait::Delivery;
use store::{Map, PageRequest};

use crate::state::MODEL_KEPT;

pub(crate) const ELSEWHERE: Map<u64, ProgramId> = Map::new("asked-elsewhere/");

pub(crate) fn of(ctx: &QueryCtx, provider: &str) -> Result<ProgramId, Error> {
    match ctx.code_of(provider)? {
        Some(_) => through(ctx, ctx.runs_as(provider)?),
        None => in_the_role(ctx),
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

/// Tells of its calls the program that has a conversation's turn. Refused where that turn is over.
pub(crate) async fn told(ctx: &Ctx, id: u64, agent: AccountNumber, op: &Op) -> Result<(), Error> {
    let program = match of_conversation(ctx, id)? {
        Some(program) => program,
        None => filler::<Op>(ctx)?,
    };
    sent(ctx, agent, program, op).await.map(drop)
}

/// None where the program asked does not speak the trait.
fn spoken<T>(said: Result<T, Error>) -> Result<Option<T>, Error> {
    match said {
        Ok(said) => Ok(Some(said)),
        Err(error) if error.code == code::UNSUPPORTED => Ok(None),
        Err(error) => Err(error),
    }
}

/// `Replies` too where nobody takes turns under the name, which `answering` says.
pub(crate) fn turns(
    ctx: &QueryCtx,
    provider: &str,
    agent: AccountNumber,
    talk: String,
) -> Result<Turns, Error> {
    let asked = Query::Turns {
        provider: provider.to_owned(),
        agent,
        talk,
    };
    let turns_by = |program: ProgramId| match ask_of::<Op>(ctx, program.clone(), &asked)? {
        Reply::Turns(turns) => Ok(turns),
        other => Err(unexpected_reply(&program, "Turns", &other)),
    };
    let turns = of(ctx, provider).and_then(turns_by);
    Ok(spoken(turns)?.unwrap_or(Turns::Replies))
}

/// `asker` is the agent the request would be sent as, and `talk` the conversation it would go on. None: it
/// is about no agent's turn, or about none of their conversations.
pub(crate) fn answering(
    ctx: &QueryCtx,
    provider: &str,
    needs: Option<Capability>,
    asker: Option<AccountNumber>,
    talk: Option<String>,
) -> Result<Answering, Error> {
    let answering = of(ctx, provider)
        .and_then(|program| answering_by(ctx, program, provider, needs, asker, talk));
    Ok(spoken(answering)?.unwrap_or(Answering::Never))
}

/// Whether an account of the provider is what it lacks to answer anybody, by whoever keeps its accounts.
pub(crate) fn lacks_an_account(ctx: &QueryCtx, provider: &str) -> Result<bool, Error> {
    let asked = Query::Standstill {
        provider: provider.to_owned(),
    };
    let stands_still = |program: ProgramId| match ask_of::<Op>(ctx, program.clone(), &asked)? {
        Reply::Standstill(why) => Ok(why.is_some()),
        other => Err(unexpected_reply(&program, "Standstill", &other)),
    };
    let stands_still = of(ctx, provider).and_then(stands_still);
    Ok(spoken(stands_still)?.unwrap_or(false))
}

/// Whether the program that a conversation's latest call went to answers now, by the provider's word.
pub(crate) fn still_answering(
    ctx: &QueryCtx,
    id: u64,
    word: &str,
    asker: AccountNumber,
    talk: String,
) -> Result<Answering, Error> {
    let answering = match of_conversation(ctx, id)? {
        Some(program) => {
            let (asker, talk) = (Some(asker), Some(talk));
            spoken(answering_by(ctx, program, word, None, asker, talk))?
        }
        None => None,
    };
    Ok(answering.unwrap_or(Answering::Never))
}

fn answering_by(
    ctx: &QueryCtx,
    program: ProgramId,
    provider: &str,
    needs: Option<Capability>,
    asker: Option<AccountNumber>,
    talk: Option<String>,
) -> Result<Answering, Error> {
    let asked = Query::Answering {
        provider: provider.to_owned(),
        needs,
        asker,
        talk,
    };
    match ask_of::<Op>(ctx, program.clone(), &asked)? {
        Reply::Answering(answering) => Ok(answering),
        other => Err(unexpected_reply(&program, "Answering", &other)),
    }
}

/// What people call a provider, whichever way settings name it.
pub(crate) fn called(ctx: &QueryCtx, provider: &str) -> String {
    let known = of(ctx, provider).and_then(|program| known(ctx, program, provider.to_owned()));
    let name = known.ok().flatten().and_then(|known| known.name.0);
    name.unwrap_or_else(|| provider.to_owned())
}

/// Said where a provider answers that a request is not taken before somebody does what `why` says. It may
/// answer others meanwhile, so it speaks of no one else.
pub(crate) fn no_answer_now(ctx: &QueryCtx, provider: &str, why: &str) -> String {
    format!("{} gives no answer now: {why}", called(ctx, provider))
}

/// Said where a provider is answered `Never`.
pub(crate) fn unknown(provider: &str) -> String {
    format!(
        "no program that takes turns runs here under the name {provider}, and the network has no account of a provider {provider}"
    )
}

fn known(ctx: &QueryCtx, program: ProgramId, provider: String) -> Result<Option<Provider>, Error> {
    let asked = Query::Of {
        provider,
        asker: None,
    };
    match ask_of::<Op>(ctx, program.clone(), &asked)? {
        Reply::Provider(known) => Ok(known.as_ref().and_then(Open::read)),
        other => Err(unexpected_reply(&program, "Provider", &other)),
    }
}

/// The word that a provider's prices, windows, models and usage are kept by, the same whichever way
/// settings name it. One whose program says none goes by its own name, so that an agent whose settings
/// name it still stands in every list.
pub(crate) fn word(ctx: &QueryCtx, provider: &str) -> Result<String, Error> {
    let known = match ctx.code_of(provider)? {
        Some(_) => of(ctx, provider)
            .and_then(|program| known(ctx, program, provider.to_owned()))
            .ok()
            .flatten(),
        None => None,
    };
    Ok(known.map_or_else(|| provider.to_owned(), |known| known.word))
}

/// The word of the provider whose accounts answer who names `provider`. None where a program does the turns
/// itself.
pub(crate) fn accounts_of(ctx: &QueryCtx, provider: &str) -> Result<Option<String>, Error> {
    if ctx.code_of(provider)?.is_none() {
        return Ok(Some(provider.to_owned()));
    }
    let program = spoken(of(ctx, provider))?;
    match program.is_some() && program == with_accounts(ctx) {
        true => word(ctx, provider).map(Some),
        false => Ok(None),
    }
}

/// How long the program that a conversation's latest call went to holds what it was sent, by the
/// provider's word. None where nobody here knows.
pub(crate) fn remembers(ctx: &QueryCtx, id: u64, word: &str) -> Result<Option<u64>, Error> {
    let Some(program) = of_conversation(ctx, id)? else {
        return Ok(None);
    };
    let known = spoken(known(ctx, program, word.to_owned()))?.flatten();
    Ok(known.and_then(|known| known.remembers))
}

/// The files beside images that a provider's models read whole, whichever way settings name it. None where
/// it says nothing of it, or can't be asked.
pub(crate) fn reads(ctx: &QueryCtx, provider: &str) -> Option<Reads> {
    let known = of(ctx, provider).and_then(|program| known(ctx, program, provider.to_owned()));
    known.ok().flatten()?.reads.0?.read()
}

/// `reads` of the provider a conversation goes on with.
pub(crate) fn reads_in(ctx: &QueryCtx, id: u64) -> Option<Reads> {
    let kept = MODEL_KEPT.get(ctx, &id).ok().flatten()?;
    reads(ctx, &kept.provider)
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

/// Those of harness's requests, delivered so, that a program has and nobody took yet.
pub(crate) fn waiting(
    ctx: &QueryCtx,
    program: &ProgramId,
    deliveries: Vec<Delivery>,
) -> Result<Vec<Delivery>, Error> {
    match ask_of::<Op>(ctx, program.clone(), &Query::Waiting { deliveries })? {
        Reply::Waiting(waiting) => Ok(waiting),
        other => Err(unexpected_reply(program, "Waiting", &other)),
    }
}

/// The computer a conversation's open request is on, or the one it waits for where no other may take it.
pub(crate) fn open_on(
    ctx: &QueryCtx,
    id: u64,
    delivery: Delivery,
) -> Result<Option<Vec<u8>>, Error> {
    let Some(program) = of_conversation(ctx, id)? else {
        return Ok(None);
    };
    let asked = Query::OpenRequests {
        asker: ctx.env().program.clone(),
        delivery,
        page: PageRequest::first(1),
    };
    let open = match ask_of::<Op>(ctx, program.clone(), &asked)? {
        Reply::OpenRequests(open) => open.items.into_iter().next(),
        other => return Err(unexpected_reply(&program, "OpenRequests", &other)),
    };
    let open = open.and_then(|open| open.read());
    Ok(open.and_then(|open| open.node.or(open.waits_for.0)))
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
