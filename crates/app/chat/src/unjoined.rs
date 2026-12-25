//! Seats JoinEveryone took in the blocks the vote or chat's name holder names, taken back a page
//! of rooms a block: in every open room, of user accounts that hold no key.
use std::collections::BTreeSet;
use std::ops::RangeInclusive;

use ::program::{Error, ExecCtx, invalid};
use store::Item;

use crate::state::{CHANNELS, MEMBERS, UNJOINED_REVOKED, Unjoin};
use crate::{AccountNumber, ChannelRow, Op, is_direct};

pub(crate) fn unjoin_revoked(
    ctx: &ExecCtx,
    since: u64,
    until: u64,
    limit: u64,
) -> Result<(), Error> {
    let again = |since, until, limit| Op::UnjoinRevoked {
        since,
        until,
        limit,
    };
    let revoked: BTreeSet<AccountNumber> = crate::joined::people(ctx)?.revoked;
    walk(
        ctx,
        &UNJOINED_REVOKED,
        (since, until, limit),
        again,
        |ctx, id, room, blocks| {
            let open = !is_direct(id) && !room.archived && !room.members_only();
            if !open {
                return Ok(());
            }
            for ((_, principal), seat) in MEMBERS.scan(ctx, MEMBERS.prefix_of(&id.to_owned()))? {
                let holds_no_key = principal.account().is_some_and(|n| revoked.contains(&n));
                let given = blocks.contains(&seat.height) && principal != room.owner;
                if given && holds_no_key {
                    crate::ops::unseat(ctx, room, principal)?;
                }
            }
            Ok(())
        },
    )
}

fn walk(
    ctx: &ExecCtx,
    item: &Item<Unjoin>,
    (since, until, limit): (u64, u64, u64),
    again: impl Fn(u64, u64, u64) -> Op,
    mut each: impl FnMut(&ExecCtx, &str, &ChannelRow, RangeInclusive<u64>) -> Result<(), Error>,
) -> Result<(), Error> {
    if limit == 0 {
        return Err(invalid("limit is how many rooms a run reads: at least 1"));
    }
    let unjoin = match item.get(ctx)? {
        Some(unjoin) => unjoin,
        None => {
            ::programs_contract::by_the_vote_or_the_names_holder(
                ctx,
                "names the blocks whose seats it takes back",
            )?;
            Unjoin {
                since,
                until,
                after: None,
                done: false,
            }
        }
    };
    if unjoin.done {
        ctx.set_return_data(abi::encode(&false));
        return Ok(());
    }
    let page = CHANNELS.batch(ctx, unjoin.after.as_deref(), limit)?;
    for (id, row) in page.rows {
        let room = crate::whose::as_owned(ctx, row)?;
        each(ctx, &id, &room, unjoin.since..=unjoin.until)?;
    }
    ctx.set_return_data(abi::encode(&page.next.is_some()));
    let next = Unjoin {
        done: page.next.is_none(),
        after: page.next,
        ..unjoin
    };
    item.put(ctx, &next);
    if next.done {
        return Ok(());
    }
    scheduler_contract::again_next_block(ctx, &again(next.since, next.until, limit))
}
