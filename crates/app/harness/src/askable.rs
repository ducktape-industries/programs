//! The agents harness runs that one account may ask, as a choice of whom to ask draws them: each
//! active agent whose script calls harness and that identity says hears the account (`Hears`), with
//! its name. `Askable` answers them all in account order, `AskableNamed` those a typed word begins,
//! `AskableOf` those of the accounts its reader names.
use ::program::{Error, Principal, QueryCtx};
use identity_contract::{AccountNumber, Standing};
use store::{Listing, PageRequest, PageResponse};

use crate::AskableAgent;
use crate::agents::{Harnessed, answers, every_harnessed, harnessed_named, running};

pub(crate) fn askable(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<AskableAgent>, Error> {
    let scope = PageRequest::scope_of(&("askable", account));
    asked_of(ctx, account, page.listing(ctx, scope)?, |page| {
        every_harnessed(ctx, page)
    })
}

pub(crate) fn askable_named(
    ctx: &QueryCtx,
    account: AccountNumber,
    starts: &str,
    page: &PageRequest,
) -> Result<PageResponse<AskableAgent>, Error> {
    let scope = PageRequest::scope_of(&("askable-named", account, starts));
    asked_of(ctx, account, page.listing(ctx, scope)?, |page| {
        harnessed_named(ctx, starts, page)
    })
}

pub(crate) fn askable_of(
    ctx: &QueryCtx,
    account: AccountNumber,
    agents: &[AccountNumber],
) -> Result<PageResponse<AskableAgent>, Error> {
    let asker = Principal::Account(account);
    let mut items = Vec::new();
    for number in agents {
        let Some(agent) = running(ctx, *number)? else {
            continue;
        };
        if answers(ctx, &agent, &asker)? {
            items.push(AskableAgent {
                agent: agent.number,
                name: agent.name,
            });
        }
    }
    Ok(PageResponse {
        height: ctx.env().height,
        items,
        next: None,
    })
}

fn asked_of(
    ctx: &QueryCtx,
    account: AccountNumber,
    listing: Listing,
    agents: impl Fn(PageRequest) -> Result<Harnessed, Error>,
) -> Result<PageResponse<AskableAgent>, Error> {
    let asker = Principal::Account(account);
    let mut after = listing.after().map(<[u8]>::to_vec);
    let mut items: Vec<AskableAgent> = Vec::new();
    loop {
        let left = listing.limit() - items.len() as u64;
        let (found, next) = agents(PageRequest::resume(after, left))?;
        for (agent, standing) in found {
            let asked = standing == Standing::Active && answers(ctx, &agent, &asker)?;
            if asked {
                items.push(AskableAgent {
                    agent: agent.number,
                    name: agent.name,
                });
            }
        }
        let full = items.len() as u64 == listing.limit();
        after = next;
        let done = full || after.is_none();
        if done {
            return Ok(listing.page(items, after));
        }
    }
}
