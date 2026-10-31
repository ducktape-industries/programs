//! The rooms each account wrote in (`POSTED_IN`): noted as it posts, and filled from the first
//! posts chat kept before it kept the list (`POSTED`).
use ::program::{Error, ExecCtx, QueryCtx, invalid};

use crate::state::{POSTED, POSTED_IN, POSTED_IN_FILLED};
use crate::{AccountNumber, Op, PageRequest, PageResponse, Principal};

pub(crate) fn posted_in(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<String>, Error> {
    Ok(POSTED_IN
        .range_of(ctx, &account, page)?
        .map(|(_, channel_id)| channel_id))
}

pub(crate) fn note_posted_in(ctx: &ExecCtx, account: AccountNumber, channel_id: &str) {
    let written_in = (account, channel_id.to_owned());
    if !POSTED_IN.has(ctx, &written_in) {
        POSTED_IN.insert(ctx, &written_in);
    }
}

pub(crate) fn fill_posted_in(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<(), Error> {
    if limit == 0 {
        return Err(invalid(
            "limit is how many rooms' first posts a run reads: at least 1",
        ));
    }
    if POSTED_IN_FILLED.get(ctx)?.is_some() {
        ctx.set_return_data(abi::encode(&None::<Vec<u8>>));
        return Ok(());
    }
    let page = POSTED.batch(ctx, after.as_deref(), limit)?;
    for ((channel_id, author), _) in &page.rows {
        if let Principal::Account(account) = author {
            note_posted_in(ctx, *account, channel_id);
        }
    }
    ctx.set_return_data(abi::encode(&page.next));
    let Some(next) = page.next else {
        POSTED_IN_FILLED.put(ctx, &());
        return Ok(());
    };
    let again = Op::FillPostedIn {
        after: Some(next),
        limit,
    };
    ownership::again_next_block(ctx, &again)
}
