//! `Cards`: every agent harness runs or keeps conversations for as a list of agents draws it, in one read: its setup without
//! its system prompt, its conversations counted, its newest and each open one asking with their
//! topics, and the ready accounts model holds over the services its turns are routed to.
use ::program::{Error, QueryCtx, invalid, not_found};
use borsh::{BorshDeserialize, BorshSerialize};
use identity_contract::AccountNumber;
use store::{PageRequest, PageResponse, PageRows};

use crate::agents::{card, every_harnessed, harnessed_agent};
use crate::external::EXTERNAL_AGENTS;
use crate::queries::topic;
use crate::{AgentCard, AgentSetup, Configured, Spoken, ThreadRow, sessions};

/// Where a page of the agents resumes: among those harness runs, by identity's cursor, and then
/// those it only keeps conversations for, each in account order.
#[derive(BorshSerialize, BorshDeserialize)]
enum Resumes {
    Run(Option<Vec<u8>>),
    Kept(Option<Vec<u8>>),
}

pub(crate) fn cards(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<AgentCard>, Error> {
    every(ctx, "cards", page)?.try_map(|number| agent_card(ctx, number))
}

pub(crate) fn agents(ctx: &QueryCtx, page: &PageRequest) -> Result<PageRows<AccountNumber>, Error> {
    Ok(every(ctx, "agents", page)?.into())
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

pub(crate) fn one(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<Box<AgentCard>>, Error> {
    match card(ctx, number)? {
        Some(setup) => Ok(Some(Box::new(drawn(ctx, number, setup)?))),
        None => Ok(None),
    }
}

fn agent_card(ctx: &QueryCtx, number: AccountNumber) -> Result<AgentCard, Error> {
    let setup = card(ctx, number)?.ok_or_else(|| {
        not_found(format!(
            "account {number} is no agent harness runs: an agent is a program account whose script calls harness (identity SetScript) with its settings file"
        ))
    })?;
    drawn(ctx, number, setup)
}

fn drawn(ctx: &QueryCtx, number: AccountNumber, setup: AgentSetup) -> Result<AgentCard, Error> {
    let spoken = |thread: ThreadRow| -> Result<Spoken, Error> {
        Ok(Spoken {
            topic: topic(ctx, thread.id)?,
            thread,
        })
    };
    let open = sessions::open(ctx, number)?;
    let asking = sessions::asking(ctx, number)?.into_iter().map(spoken);
    let asking = asking.collect::<Result<Vec<_>, _>>()?;
    let serving = match &setup.configured {
        Configured::Provided { provider, .. } => Some(crate::turns::ready(ctx, provider)?),
        _ => None,
    };
    Ok(AgentCard {
        open,
        closed: sessions::opened_by(ctx, number)?.saturating_sub(open),
        last_time: sessions::moved(ctx, number)?.unwrap_or(0),
        newest: sessions::newest(ctx, number)?.map(spoken).transpose()?,
        asking,
        serving,
        setup,
    })
}
