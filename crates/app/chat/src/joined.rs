//! Every user joined to each room open to every poster and not archived, and each room's owner
//! to its own, a page a block from where chat's own walk stopped, once; every non-direct room's
//! seats counted: for a network whose rooms were heard before a seat was a join.
use ::program::{Error, ExecCtx, QueryCtx, invalid, unexpected_reply};

use abi::role::identity::{Kind, Query, Reply};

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
    let users = users(ctx)?;
    let page = CHANNELS.batch(ctx, after.as_deref(), limit)?;
    for (id, room) in &page.rows {
        if is_direct(id) {
            continue;
        }
        let joins = !room.archived;
        if joins {
            crate::ops::seat(ctx, id, room.owner.clone())?;
        }
        let joins_everyone = joins && !room.members_only();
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
    ownership::again_next_block(ctx, &Op::JoinEveryone { limit })
}

fn users(ctx: &QueryCtx) -> Result<Vec<AccountNumber>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let mut users = Vec::new();
    let mut after = None;
    loop {
        let asked = Query::Profiles { after, limit: 1000 };
        let (profiles, next) = match ctx.query::<Query, Reply>(&identity, &asked)? {
            Reply::Profiles { profiles, next } => (profiles, next),
            other => return Err(unexpected_reply(&identity, "Profiles", &other)),
        };
        let numbers = profiles
            .into_iter()
            .filter(|profile| profile.kind == Kind::User);
        users.extend(numbers.map(|profile| profile.number));
        match next {
            Some(next) => after = Some(next),
            None => return Ok(users),
        }
    }
}
