//! `Askable`: the agents harness runs that one account may ask, in account order, a page at a
//! time: each active agent whose script calls harness and that identity says hears the account
//! (`Hears`), with its name, as a choice of whom to ask draws it.
use ::program::{Error, Principal, QueryCtx};
use identity_contract::{AccountNumber, Standing};
use store::{PageRequest, PageResponse};

use crate::AskableAgent;
use crate::agents::{answers, every_harnessed};

pub(crate) fn askable(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<AskableAgent>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&("askable", account)))?;
    let asker = Principal::Account(account);
    let mut after = listing.after().map(<[u8]>::to_vec);
    let mut items: Vec<AskableAgent> = Vec::new();
    loop {
        let left = listing.limit() - items.len() as u64;
        let (agents, next) = every_harnessed(ctx, PageRequest::resume(after, left))?;
        for (agent, standing) in agents {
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
