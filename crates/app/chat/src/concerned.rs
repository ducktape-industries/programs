//! Who a room's messages after a seq may be meant for: every account `notice::why` could name for
//! one of them, so a notifier that runs for many accounts asks only theirs again.
use std::collections::BTreeSet;

use ::program::{Error, QueryCtx};
use store::{PageRequest, PageResponse};

use crate::attributed::{mentioned, room_mentions};
use crate::state::{
    CHANNELS, HEADS, LISTENERS, MEMBERS, MENTIONED, PARTICIPANTS, POSTED, Stored, stored,
    stored_between,
};
use crate::{AccountNumber, MsgRow, Principal, dm_peers, foreign_dm_peers};

pub(crate) fn concerned(
    ctx: &QueryCtx,
    channel_id: String,
    after: u64,
    page: &PageRequest,
) -> Result<PageResponse<AccountNumber>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&(&channel_id, after)))?;
    let accounts = accounts(ctx, &channel_id, after)?;
    Ok(listing.reply(
        accounts
            .into_iter()
            .map(|account| (account.to_be_bytes().to_vec(), account)),
    ))
}

fn accounts(
    ctx: &QueryCtx,
    channel_id: &str,
    after: u64,
) -> Result<BTreeSet<AccountNumber>, Error> {
    let mut accounts = BTreeSet::new();
    if let Some((a, b)) = dm_peers(channel_id) {
        accounts.extend([a, b]);
        return Ok(accounts);
    }
    if let Some((account, _)) = foreign_dm_peers(channel_id) {
        accounts.insert(account);
        return Ok(accounts);
    }
    let id = channel_id.to_owned();
    let head = HEADS.get(ctx, &id)?.unwrap_or(0);
    if head <= after {
        return Ok(accounts);
    }
    let rows: Vec<MsgRow> = stored_between(ctx, channel_id, after + 1, head + 1)?
        .into_iter()
        .map(Stored::row)
        .collect();
    let mut roots = BTreeSet::new();
    let mut room_wide = false;
    for row in &rows {
        if let Some(notice) = row.notice() {
            accounts.extend(notice.concerns.iter().copied());
        }
        accounts.extend(mentioned(&row.blocks));
        room_wide |= room_mentions(&row.blocks).any(|mention| mention.reaches_people(true));
        match row.thread {
            Some(root) => {
                roots.insert(root);
            }
            None => room_wide = true,
        }
    }
    for root in roots {
        if let Some(row) = stored(ctx, &(id.clone(), root))?.map(Stored::row) {
            accounts.extend(account_of(&row.author));
            accounts.extend(mentioned(&row.blocks));
        }
        let thread = (id.clone(), root);
        for ((_, _, who), _) in PARTICIPANTS.scan(ctx, PARTICIPANTS.prefix_of(&thread))? {
            accounts.extend(account_of(&who));
        }
        for ((_, _, who), _) in MENTIONED.scan(ctx, MENTIONED.prefix_of(&thread))? {
            accounts.extend(account_of(&who));
        }
    }
    for ((_, account), _) in LISTENERS.scan(ctx, LISTENERS.prefix_of(&id))? {
        accounts.insert(account);
    }
    if room_wide {
        for ((_, who), _) in POSTED.scan(ctx, POSTED.prefix_of(&id))? {
            accounts.extend(account_of(&who));
        }
        if let Some(room) = CHANNELS.get(ctx, &id)? {
            accounts.extend(account_of(&room.owner));
            if room.members_only() {
                for ((_, who), _) in MEMBERS.scan(ctx, MEMBERS.prefix_of(&id))? {
                    accounts.extend(account_of(&who));
                }
            }
        }
    }
    Ok(accounts)
}

fn account_of(principal: &Principal) -> Option<AccountNumber> {
    match principal {
        Principal::Account(number) => Some(*number),
        _ => None,
    }
}
