//! `Cards`: every agent harness runs or keeps conversations for as a list of agents draws it, in one read: its setup without
//! its system prompt, its conversations counted, its newest and each open one asking with their
//! topics, and the ready accounts model holds over the services its turns are routed to.
use ::program::{Error, QueryCtx, not_found, unexpected_reply};
use identity_contract::{self as identity, AccountNumber};
use store::{PageRequest, PageResponse, PageRows};

use crate::agents::{card, harnessed};
use crate::queries::{threads, topic};
use crate::{AgentCard, AgentSetup, Asking, Configured, Spoken, ThreadRow};

// A page of the agents, in account order: the cursor is the last agent's number.
pub(crate) fn cards(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<AgentCard>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&"cards"))?;
    let agents = harnessed_or_keeping_conversations_in_account_order(ctx)?
        .into_iter()
        .map(|number| (number.to_be_bytes().to_vec(), number));
    listing
        .reply(agents)
        .try_map(|number| agent_card(ctx, number))
}

pub(crate) fn agents(ctx: &QueryCtx, page: &PageRequest) -> Result<PageRows<AccountNumber>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&"agents"))?;
    let agents = harnessed_or_keeping_conversations_in_account_order(ctx)?
        .into_iter()
        .map(|number| (number.to_be_bytes().to_vec(), number));
    Ok(listing.reply(agents).into())
}

fn harnessed_or_keeping_conversations_in_account_order(
    ctx: &QueryCtx,
) -> Result<Vec<AccountNumber>, Error> {
    let role = ctx.env().role(abi::role::IDENTITY)?.clone();
    let mut numbers = Vec::new();
    let mut after = None;
    loop {
        let asked = identity::Query::Profiles {
            after,
            limit: u32::MAX,
        };
        let (profiles, next) = match ctx.query::<identity::Query, identity::Reply>(&role, &asked)? {
            identity::Reply::Profiles { profiles, next } => (profiles, next),
            other => return Err(unexpected_reply(&role, "Profiles", &other)),
        };
        let harnessing = profiles.iter().filter(|profile| {
            let runs_here = harnessed(profile, &ctx.env().program).is_some();
            runs_here || crate::external::keeps_conversations(ctx, profile.number)
        });
        numbers.extend(harnessing.map(|profile| profile.number));
        match next {
            Some(number) => after = Some(number),
            None => return Ok(numbers),
        }
    }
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
            "account {number} is no agent whose script calls harness"
        ))
    })?;
    drawn(ctx, number, setup)
}

fn drawn(ctx: &QueryCtx, number: AccountNumber, setup: AgentSetup) -> Result<AgentCard, Error> {
    let rows = threads(ctx, number, &PageRequest::every())?.items;
    let spoken = |thread: &ThreadRow| -> Result<Spoken, Error> {
        Ok(Spoken {
            thread: thread.clone(),
            topic: topic(ctx, thread.id)?,
        })
    };
    let open = rows.iter().filter(|row| !row.closed).count() as u64;
    let asking = rows
        .iter()
        .filter(|row| !row.closed && row.asking != Asking::Idle)
        .map(spoken)
        .collect::<Result<Vec<_>, _>>()?;
    let serving = match &setup.configured {
        Configured::Provided { provider, .. } => Some(crate::turns::ready(ctx, provider)?),
        _ => None,
    };
    Ok(AgentCard {
        open,
        closed: rows.len() as u64 - open,
        last_time: rows.iter().map(|row| row.last_time).max().unwrap_or(0),
        newest: rows.first().map(spoken).transpose()?,
        asking,
        serving,
        setup,
    })
}
