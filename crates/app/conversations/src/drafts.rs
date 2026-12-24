//! What an account has begun to write and not sent, kept for its own devices: a row a place, under
//! a name and in bytes only they make out. A write names the row it replaces, so a device that has
//! not taken in what another kept is refused and takes that in first.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, QueryCtx, invalid, stale};

use crate::reader::Reader;
use crate::state::{DRAFT_LAST, DRAFTS};
use crate::{AccountNumber, DraftWrite, KeptDraft};

pub(crate) fn keep(ctx: &ExecCtx, drafts: Vec<DraftWrite>) -> Result<(), Error> {
    let account = ctx.sender_account()?;
    let places: BTreeSet<_> = drafts.iter().map(|draft| draft.place).collect();
    if places.len() < drafts.len() {
        return Err(invalid("each place is named once"));
    }
    for draft in &drafts {
        let standing = DRAFTS.get(ctx, &(account, draft.place))?;
        let standing = standing.map(|kept| kept.at);
        if standing != draft.over {
            return Err(stale(format!(
                "this replaces {}, and {} stands: take that in first",
                numbered(draft.over),
                numbered(standing)
            )));
        }
    }
    let mut last = DRAFT_LAST.get(ctx, &account)?.unwrap_or(0);
    for draft in drafts {
        let place = (account, draft.place);
        let Some(sealed) = draft.sealed else {
            DRAFTS.remove(ctx, &place);
            continue;
        };
        last += 1;
        DRAFTS.put(ctx, &place, &KeptDraft { at: last, sealed });
    }
    DRAFT_LAST.put(ctx, &account, &last);
    Ok(())
}

fn numbered(at: Option<u64>) -> String {
    at.map_or("no draft".into(), |at| format!("draft {at}"))
}

pub(crate) fn kept(
    ctx: &QueryCtx,
    reader: &Reader,
    account: AccountNumber,
    places: Vec<[u8; 32]>,
) -> Result<Vec<Option<KeptDraft>>, Error> {
    reader.is(ctx, account)?;
    let kept = places
        .into_iter()
        .map(|place| DRAFTS.get(ctx, &(account, place)));
    kept.collect()
}
