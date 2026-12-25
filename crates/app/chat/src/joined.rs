//! Every user that holds a key joined to each unarchived room open to every poster and not listed
//! only for the involved, each unarchived room's owner to its own, every non-direct room's seats
//! counted; a page a block from where chat's walk stopped, once: for rooms heard before seats.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, QueryCtx, invalid, unexpected_reply};
use store::PageRequest;

use crate::state::{CHANNELS, JOINED_EVERYONE, JoinWalk, MEMBERS, SEAT_COUNTS};
use crate::{AccountNumber, Op, Principal, is_direct};

pub(crate) fn join_everyone(ctx: &ExecCtx, limit: u64) -> Result<(), Error> {
    if limit == 0 {
        return Err(invalid(
            "limit is how many rooms a run joins everyone to: at least 1",
        ));
    }
    let after = match JOINED_EVERYONE.get(ctx)? {
        Some(JoinWalk::Done) => {
            ctx.set_return_data(abi::encode(&false));
            return Ok(());
        }
        Some(JoinWalk::After(key)) => Some(key),
        None => None,
    };
    let users = people(ctx)?.holding_keys;
    let page = CHANNELS.batch(ctx, after.as_deref(), limit)?;
    for (id, room) in &page.rows {
        if is_direct(id) {
            continue;
        }
        let joins = !room.archived;
        if joins {
            let owner = crate::whose::as_owned(ctx, room.clone())?.owner;
            crate::ops::seat(ctx, id, owner)?;
        }
        let open = joins && !room.members_only();
        let joins_everyone = open && !crate::ops::lists_for_involved(ctx, id)?;
        if joins_everyone {
            for &account in &users {
                crate::ops::seat(ctx, id, Principal::Account(account))?;
            }
        }
        let seats = MEMBERS.scan(ctx, MEMBERS.prefix_of(id))?.len() as u64;
        SEAT_COUNTS.put(ctx, id, &seats);
    }
    ctx.set_return_data(abi::encode(&page.next.is_some()));
    let Some(next) = page.next else {
        JOINED_EVERYONE.put(ctx, &JoinWalk::Done);
        return Ok(());
    };
    JOINED_EVERYONE.put(ctx, &JoinWalk::After(next));
    scheduler_contract::again_next_block(ctx, &Op::JoinEveryone { limit })
}

pub(crate) struct People {
    pub(crate) holding_keys: Vec<AccountNumber>,
    pub(crate) revoked: BTreeSet<AccountNumber>,
}

pub(crate) fn people(ctx: &QueryCtx) -> Result<People, Error> {
    use ::identity_contract::{Control, Query, Reply};
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let mut people = People {
        holding_keys: Vec::new(),
        revoked: BTreeSet::new(),
    };
    let mut after = None;
    loop {
        let page = PageRequest {
            after,
            limit: Some(1000),
        };
        let accounts = match ctx.query::<Query, Reply>(&identity, &Query::List { page })? {
            Reply::Accounts(accounts) => accounts,
            other => return Err(unexpected_reply(&identity, "Accounts", &other)),
        };
        for account in accounts.items {
            let Control::User { keys } = &account.control else {
                continue;
            };
            if keys.is_empty() {
                people.revoked.insert(account.number);
            } else {
                people.holding_keys.push(account.number);
            }
        }
        match accounts.next {
            Some(next) => after = Some(next),
            None => return Ok(people),
        }
    }
}
