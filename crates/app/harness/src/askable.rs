//! `Askable`: the agents harness runs that one account may ask, in account order, a page at a
//! time: each active agent whose script calls harness and that identity says hears the account
//! (`Hears`), with its name, as a choice of whom to ask draws it.
use ::program::{Error, Principal, QueryCtx, invalid, unexpected_reply};
use identity_contract::{self as identity, AccountNumber};
use store::{PageRequest, PageResponse};

use crate::AskableAgent;
use crate::agents::{answers, runs_here};

// identity's profiles after the cursor, a page's limit at a time, until the page is full; the
// cursor is the last agent listed
pub(crate) fn askable(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<AskableAgent>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&("askable", account)))?;
    let role = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asker = Principal::Account(account);
    let chunk = u32::try_from(listing.limit()).unwrap_or(u32::MAX);
    let mut after = listing.after().map(number_of).transpose()?;
    let mut items: Vec<AskableAgent> = Vec::new();
    loop {
        let asked = identity::Query::Profiles {
            after,
            limit: chunk,
        };
        let (profiles, next) = match ctx.query::<identity::Query, identity::Reply>(&role, &asked)? {
            identity::Reply::Profiles { profiles, next } => (profiles, next),
            other => return Err(unexpected_reply(&role, "Profiles", &other)),
        };
        for profile in &profiles {
            let Some(agent) = runs_here(profile, &ctx.env().program) else {
                continue;
            };
            if !answers(ctx, &agent, &asker)? {
                continue;
            }
            if items.len() as u64 == listing.limit() {
                let last = items.last().map(|kept| kept.agent.to_be_bytes().to_vec());
                return Ok(listing.page(items, last));
            }
            items.push(AskableAgent {
                agent: agent.number,
                name: agent.name,
            });
        }
        match next {
            Some(number) => after = Some(number),
            None => return Ok(listing.page(items, None)),
        }
    }
}

fn number_of(cursor: &[u8]) -> Result<AccountNumber, Error> {
    <[u8; 8]>::try_from(cursor)
        .map(u64::from_be_bytes)
        .map_err(|_| invalid("an askable cursor is an account number"))
}
