//! Every agent harness runs or keeps conversations for, as a list of agents draws it: `Cards` answers
//! all of it in one read. For a reader that keeps the list current, `Setups` answers how they are set
//! up, which seldom moves, `AgentNow` what one of them does now, which moves as it works, and `Serving`
//! whether anyone would take a new turn of it, or the next of one conversation, which moves with what
//! answers agents.
use ::program::{Error, QueryCtx, invalid, not_found};
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSerialize};
use harness_provider_trait::Answering;
use identity_role::AccountNumber;
use store::{PageRequest, PageResponse, PageRows};

use crate::agents::{card, every_harnessed, harnessed_agent, unprompted};
use crate::external::EXTERNAL_AGENTS;
use crate::model_program::{accounts_of, answering, called, lacks_an_account, unknown};
use crate::sight::Sight;
use crate::threads::lasting;
use crate::{
    AgentCard, AgentNow, AgentSetup, Configured, ListedSetup, Serving, ServingOf, Spoken,
    ThreadRow, model_change, sessions, under_way, whole_turns,
};

/// Where a page of the agents resumes: among those harness runs, by identity's cursor, and then
/// those it only keeps conversations for, each in account order.
#[derive(BorshSerialize, BorshDeserialize)]
enum Resumes {
    Run(Option<Vec<u8>>),
    Kept(Option<Vec<u8>>),
}

pub(crate) fn cards(
    ctx: &QueryCtx,
    sight: &Sight,
    page: &PageRequest,
) -> Result<PageResponse<AgentCard>, Error> {
    every(ctx, "cards", page)?.try_map(|number| agent_card(ctx, sight, number))
}

pub(crate) fn agents(ctx: &QueryCtx, page: &PageRequest) -> Result<PageRows<AccountNumber>, Error> {
    Ok(every(ctx, "agents", page)?.into())
}

pub(crate) fn setups(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageRows<Open<ListedSetup>>, Error> {
    let PageResponse { items, next, .. } = every(ctx, "setups", page)?;
    let mut setups = Vec::new();
    for number in items {
        setups.extend(unprompted(ctx, number)?.as_ref().map(Open::of));
    }
    Ok(PageRows {
        items: setups,
        next,
    })
}

pub(crate) fn now(
    ctx: &QueryCtx,
    sight: &Sight,
    agent: AccountNumber,
) -> Result<Open<AgentNow>, Error> {
    Ok(Open::of(&AgentNow {
        last_time: sessions::moved(ctx, agent)?,
        newest: newest(ctx, sight, agent)?,
        asking: asking(ctx, sight, agent)?,
        under_way: under_way::under_way_of(ctx, agent)?,
    }))
}

pub(crate) fn serving(ctx: &QueryCtx, of: ServingOf) -> Result<Option<Serving>, Error> {
    let next = match of {
        ServingOf::Agent(agent) => a_new_turn(ctx, agent)?,
        ServingOf::Conversation(id) => the_next_turn(ctx, id)?,
    };
    let Some(NextTurn {
        agent,
        provider,
        talk,
    }) = next
    else {
        return Ok(None);
    };
    let accounts_of = accounts_of(ctx, &provider)?.map(|_| called(ctx, &provider));
    let answering = answering(ctx, &provider, None, Some(agent), talk)?;
    let may_lack_one = matches!(answering, Answering::Held(_) | Answering::Never);
    let lacks_an_account =
        may_lack_one && accounts_of.is_some() && lacks_an_account(ctx, &provider)?;
    let (ready, held) = match answering {
        Answering::Now(ready) => (ready, None),
        Answering::Later => (0, None),
        Answering::Held(why) | Answering::Refused(why) => (0, Some(why)),
        Answering::Never => (0, Some(unknown(&provider))),
    };
    Ok(Some(Serving {
        ready,
        held,
        accounts_of,
        lacks_an_account,
    }))
}

/// A turn nobody asked for yet: whose it would be, the provider it would go to, and the talk it would go
/// on. None: it would begin one.
struct NextTurn {
    agent: AccountNumber,
    provider: String,
    talk: Option<String>,
}

fn a_new_turn(ctx: &QueryCtx, agent: AccountNumber) -> Result<Option<NextTurn>, Error> {
    let setup = unprompted(ctx, agent)?;
    let provider = setup.and_then(|setup| named_by(setup.configured));
    Ok(provider.map(|provider| NextTurn {
        agent,
        provider,
        talk: None,
    }))
}

/// None too while its model is being changed: which of the two its next turn goes to is decided as that is
/// asked.
fn the_next_turn(ctx: &QueryCtx, id: u64) -> Result<Option<NextTurn>, Error> {
    let Some(one) = lasting(ctx, id)?.filter(|one| !one.closed) else {
        return Ok(None);
    };
    if model_change::active(ctx, id)? {
        return Ok(None);
    }
    let setup = crate::kept::thread_card(ctx, id)?;
    let Some(provider) = setup.and_then(|setup| named_by(setup.configured)) else {
        return Ok(None);
    };
    Ok(Some(NextTurn {
        agent: one.agent,
        provider,
        talk: Some(whole_turns::talk_of(ctx, &one)?),
    }))
}

fn named_by(configured: Configured) -> Option<String> {
    match configured {
        Configured::Provided { provider, .. } => Some(provider),
        _ => None,
    }
}

fn newest(ctx: &QueryCtx, sight: &Sight, agent: AccountNumber) -> Result<Option<Spoken>, Error> {
    let newest = sessions::newest(ctx, agent)?;
    newest.map(|thread| spoken(sight, thread)).transpose()
}

fn asking(ctx: &QueryCtx, sight: &Sight, agent: AccountNumber) -> Result<Vec<Spoken>, Error> {
    let asking = sessions::asking(ctx, agent)?.into_iter();
    asking.map(|thread| spoken(sight, thread)).collect()
}

fn spoken(sight: &Sight, thread: ThreadRow) -> Result<Spoken, Error> {
    Ok(Spoken {
        topic: sight.topic(thread.id)?,
        thread,
    })
}

fn every(
    ctx: &QueryCtx,
    scope: &str,
    page: &PageRequest,
) -> Result<PageResponse<AccountNumber>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&scope))?;
    let resumes = listing.after().map(abi::decode::<Resumes>).transpose();
    let resumes = resumes.map_err(|fault| invalid(fault.sentence))?;
    let mut numbers = Vec::new();
    let mut kept_after = None;
    match resumes.unwrap_or(Resumes::Run(None)) {
        Resumes::Run(after) => {
            let asked = PageRequest::resume(after, listing.limit());
            let (run, next) = every_harnessed(ctx, asked)?;
            numbers.extend(run.into_iter().map(|(agent, _)| agent.number));
            if next.is_some() {
                return Ok(listing.page(numbers, Some(abi::encode(&Resumes::Run(next)))));
            }
        }
        Resumes::Kept(after) => kept_after = after,
    }
    let left = listing.limit() - numbers.len() as u64;
    if left == 0 {
        return Ok(listing.page(numbers, Some(abi::encode(&Resumes::Kept(None)))));
    }
    let kept = EXTERNAL_AGENTS.batch(ctx, kept_after.as_deref(), left)?;
    for (number, ()) in kept.rows {
        let run_too = harnessed_agent(ctx, number)?.is_some();
        if !run_too {
            numbers.push(number);
        }
    }
    let next = kept
        .next
        .map(|next| abi::encode(&Resumes::Kept(Some(next))));
    Ok(listing.page(numbers, next))
}

pub(crate) fn one(
    ctx: &QueryCtx,
    sight: &Sight,
    number: AccountNumber,
) -> Result<Option<Box<AgentCard>>, Error> {
    match card(ctx, number)? {
        Some(setup) => Ok(Some(Box::new(drawn(ctx, sight, number, setup)?))),
        None => Ok(None),
    }
}

fn agent_card(ctx: &QueryCtx, sight: &Sight, number: AccountNumber) -> Result<AgentCard, Error> {
    let setup = card(ctx, number)?.ok_or_else(|| {
        not_found(format!(
            "account {number} is no agent harness runs: an agent is a program account whose script calls harness (identity's SetAccount, `script`) with its settings file"
        ))
    })?;
    drawn(ctx, sight, number, setup)
}

fn drawn(
    ctx: &QueryCtx,
    sight: &Sight,
    number: AccountNumber,
    setup: AgentSetup,
) -> Result<AgentCard, Error> {
    let open = sessions::open(ctx, number)?;
    let serving = match &setup.configured {
        Configured::Provided { provider, .. } => {
            Some(match answering(ctx, provider, None, Some(number), None)? {
                Answering::Now(accounts) => accounts,
                Answering::Later => 1,
                Answering::Held(_) | Answering::Refused(_) | Answering::Never => 0,
            })
        }
        _ => None,
    };
    Ok(AgentCard {
        open,
        closed: sessions::opened_by(ctx, number)?.saturating_sub(open),
        last_time: sessions::moved(ctx, number)?.unwrap_or(0),
        newest: newest(ctx, sight, number)?,
        asking: asking(ctx, sight, number)?,
        serving,
        setup,
    })
}
