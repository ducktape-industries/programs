//! Each account's saved messages: an account saves a message for itself and takes it back out;
//! they list newest saved first, and by room for the marks a room shows.
use ::program::{Error, ExecCtx, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};
use store::{PageRequest, PageResponse};

use crate::reader::Reader;
use crate::state::{SAVED, SAVED_AT, message, newest_first, stored};
use crate::{AccountNumber, MsgRow};

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
pub struct SavedMessage {
    pub saved_at: u64,
    pub message: MsgRow,
}

pub(crate) fn save(
    ctx: &ExecCtx,
    account: AccountNumber,
    root_key: String,
    seq: u64,
    saved: bool,
) -> Result<(), Error> {
    let at = (account, root_key.clone(), seq);
    match (saved, SAVED_AT.get(ctx, &at)?) {
        (true, Some(_)) | (false, None) => Ok(()),
        (true, None) => {
            message(ctx, &root_key, seq)?;
            let time = ctx.env().time;
            SAVED_AT.put(ctx, &at, &time);
            SAVED.insert(ctx, &(account, newest_first(time), root_key, seq));
            Ok(())
        }
        (false, Some(time)) => {
            SAVED_AT.remove(ctx, &at);
            SAVED.remove(ctx, &(account, newest_first(time), root_key, seq));
            Ok(())
        }
    }
}

pub(crate) fn saved(
    ctx: &QueryCtx,
    reader: &Reader,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<SavedMessage>, Error> {
    let listed = SAVED.range_of(ctx, &account, page)?;
    let mut items = Vec::new();
    for (_, newest, root_key, seq) in listed.items {
        if !reader.may_read(ctx, &root_key)? {
            continue;
        }
        if let Some(kept) = stored(ctx, &(root_key, seq))? {
            items.push(SavedMessage {
                saved_at: newest_first(newest),
                message: kept.row(),
            });
        }
    }
    Ok(PageResponse {
        height: listed.height,
        items,
        next: listed.next,
    })
}

pub(crate) fn saved_in(
    ctx: &QueryCtx,
    reader: &Reader,
    account: AccountNumber,
    root_key: String,
    page: &PageRequest,
) -> Result<PageResponse<u64>, Error> {
    reader.room(ctx, &root_key)?;
    Ok(SAVED_AT
        .range_of(ctx, &(account, root_key), page)?
        .map(|((_, _, seq), _)| seq))
}
