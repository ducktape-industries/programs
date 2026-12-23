//! Where each account takes part: each discussion's newest message from someone else since it took
//! part, so a reader asks whether a place holds anything past where its device has read it to. A
//! message by someone the reader blocks lights nothing, told as they read (`spoken`), whether it
//! came before the block or after.
use ::program::{Error, ExecCtx, QueryCtx};
use store::PageRequest;

use crate::blocked::Blocker;
use crate::discussion::Discussion;
use crate::spoken::{first_shown, newest_shown};
use crate::state::{INVOLVED, INVOLVED_BY_TIP, ROOTS, newest_first};
use crate::{AccountNumber, MsgRow, Principal, ReadPosition};

pub(crate) fn noted(
    ctx: &ExecCtx,
    discussion: &Discussion,
    row: &MsgRow,
    taking_part: &[AccountNumber],
) -> Result<(), Error> {
    for &account in taking_part {
        if row.author == Principal::Account(account) {
            continue;
        }
        let key = (account, discussion.root_key.clone(), discussion.thread);
        let tip = INVOLVED.get(ctx, &key)?;
        if tip.is_some_and(|tip| tip >= row.seq) {
            continue;
        }
        if let Some(tip) = tip {
            let moved = (account, key.1.clone(), newest_first(tip), key.2);
            INVOLVED_BY_TIP.remove(ctx, &moved);
        }
        INVOLVED.put(ctx, &key, &row.seq);
        let by_tip = (account, key.1.clone(), newest_first(row.seq), key.2);
        INVOLVED_BY_TIP.insert(ctx, &by_tip);
    }
    Ok(())
}

pub(crate) fn unread(
    ctx: &QueryCtx,
    account: AccountNumber,
    mut blocker: Option<&mut Blocker>,
    root_key: &str,
    position: &ReadPosition,
) -> Result<bool, Error> {
    if timeline_unread(ctx, account, blocker.as_deref_mut(), root_key, position)? {
        return Ok(true);
    }
    let head = (account, root_key.to_owned());
    let mut after = None;
    loop {
        let page = PageRequest { after, limit: None };
        let tips = INVOLVED_BY_TIP.range_of(ctx, &head, &page)?;
        for (_, _, newest, thread) in tips.items {
            let tip = newest_first(newest);
            if tip <= position.since {
                return Ok(false);
            }
            if tip <= read_to(position, thread, tip) {
                continue;
            }
            let at = (root_key, thread);
            let shown = match newest_shown(ctx, blocker.as_deref_mut(), at, tip)? {
                Some(newest) => Some(newest),
                None => first_shown(ctx, blocker.as_deref_mut(), at)?,
            };
            let lit = shown.is_some_and(|shown| {
                let read = read_to(position, thread, shown.seq).max(position.since);
                shown.author != Some(account) && shown.seq > read
            });
            if lit {
                return Ok(true);
            }
        }
        let Some(next) = tips.next else {
            return Ok(false);
        };
        after = Some(next);
    }
}

fn read_to(position: &ReadPosition, thread: Option<u64>, tip: u64) -> u64 {
    let the_root_itself = thread == Some(tip);
    match the_root_itself {
        true => position.cursor(None).max(position.cursor(thread)),
        false => position.cursor(thread),
    }
}

fn timeline_unread(
    ctx: &QueryCtx,
    account: AccountNumber,
    blocker: Option<&mut Blocker>,
    root_key: &str,
    position: &ReadPosition,
) -> Result<bool, Error> {
    let peers = crate::opened::peers(ctx, root_key)?.unwrap_or_default();
    let follows = crate::opened::follows(ctx, root_key, account) | peers.contains(&account);
    if !follows {
        return Ok(false);
    }
    let newest = ROOTS.range_of(ctx, &root_key.to_owned(), &PageRequest::first(1))?;
    let Some((_, at)) = newest.items.into_iter().next() else {
        return Ok(false);
    };
    let (seq, read) = (newest_first(at), position.cursor(None));
    if seq <= read {
        return Ok(false);
    }
    let shown = newest_shown(ctx, blocker, (root_key, None), seq)?;
    Ok(shown.is_some_and(|shown| shown.author != Some(account) && shown.seq > read))
}
