//! The seats JoinEveryone took in rooms whose meta lists them only for the involved, taken back:
//! each seat taken in the blocks the vote or chat's name holder names, of anyone seat_involved
//! would not have seated since and who owns nothing there and doesn't listen; a page a block.
use std::ops::RangeInclusive;

use ::program::{Error, ExecCtx, invalid};

use crate::attributed::mentioned;
use crate::state::{
    CHANNELS, HEADS, LISTENERS, MEMBERS, MENTIONED, PARTICIPANTS, POSTED, Stored, UNJOINED, Unjoin,
    channel, stored, stored_between,
};
use crate::{Op, Principal};

pub(crate) fn unjoin_uninvolved(
    ctx: &ExecCtx,
    since: u64,
    until: u64,
    limit: u64,
) -> Result<(), Error> {
    if limit == 0 {
        return Err(invalid("limit is how many rooms a run reads: at least 1"));
    }
    let unjoin = match UNJOINED.get(ctx)? {
        Some(unjoin) => unjoin,
        None => {
            ::programs::by_the_vote_or_the_names_holder(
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
    for (id, room) in &page.rows {
        let open = !room.archived && !room.members_only();
        let walked = open && crate::ops::lists_for_involved(ctx, id)?;
        if walked {
            take_back(ctx, id, unjoin.since..=unjoin.until)?;
        }
    }
    ctx.set_return_data(abi::encode(&page.next.is_some()));
    let next = Unjoin {
        done: page.next.is_none(),
        after: page.next,
        ..unjoin
    };
    UNJOINED.put(ctx, &next);
    if next.done {
        return Ok(());
    }
    let again = Op::UnjoinUninvolved {
        since: next.since,
        until: next.until,
        limit,
    };
    ownership::again_next_block(ctx, &again)
}

fn take_back(ctx: &ExecCtx, id: &str, blocks: RangeInclusive<u64>) -> Result<(), Error> {
    let id = id.to_owned();
    let room = channel(ctx, &id)?;
    let mut involved = vec![room.owner.clone()];
    let posted = POSTED.scan(ctx, POSTED.prefix_of(&id))?;
    involved.extend(posted.into_iter().map(|((_, who), _)| who));
    let replied = PARTICIPANTS.scan(ctx, PARTICIPANTS.prefix_of(&id))?;
    involved.extend(replied.into_iter().map(|((_, _, who), _)| who));
    let in_threads = MENTIONED.scan(ctx, MENTIONED.prefix_of(&id))?;
    involved.extend(in_threads.into_iter().map(|((_, _, who), _)| who));
    involved.extend(mentioned_since(ctx, &id, *blocks.start())?);
    let listening = LISTENERS.scan(ctx, LISTENERS.prefix_of(&id))?;
    involved.extend(
        listening
            .into_iter()
            .map(|((_, account), _)| Principal::Account(account)),
    );
    for ((_, principal), seat) in MEMBERS.scan(ctx, MEMBERS.prefix_of(&id))? {
        let taken_in_the_blocks = blocks.contains(&seat.height);
        let takes_back = taken_in_the_blocks && !involved.contains(&principal);
        if takes_back {
            crate::ops::unseat(ctx, &room, principal)?;
        }
    }
    Ok(())
}

fn mentioned_since(ctx: &ExecCtx, id: &str, since: u64) -> Result<Vec<Principal>, Error> {
    let head = HEADS.get(ctx, &id.to_owned())?.unwrap_or(0);
    let (mut lo, mut hi) = (0, head + 1);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let row = stored(ctx, &(id.to_owned(), mid))?.map(Stored::row);
        match row.is_some_and(|row| row.height < since) {
            true => lo = mid + 1,
            false => hi = mid,
        }
    }
    let mut accounts = Vec::new();
    for row in stored_between(ctx, id, lo, head + 1)?
        .into_iter()
        .map(Stored::row)
    {
        accounts.extend(mentioned(&row.blocks).map(Principal::Account));
    }
    Ok(accounts)
}
