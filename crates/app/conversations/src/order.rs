//! The conversations each account wrote in the timeline of (`POSTED_IN`), noted as it posts.
use ::program::{Error, ExecCtx, QueryCtx};

use crate::state::POSTED_IN;
use crate::{AccountNumber, PageRequest, PageResponse, Resource};

pub(crate) fn posted_in(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Resource>, Error> {
    let page = POSTED_IN
        .range_of(ctx, &account, page)?
        .map(|(_, root_key)| root_key);
    Ok(crate::listen::resources(page, |key| key.as_str()).map(|(resource, _)| resource))
}

pub(crate) fn has_posted(ctx: &QueryCtx, account: AccountNumber, root_key: String) -> bool {
    POSTED_IN.has(ctx, &(account, root_key))
}

pub(crate) fn note_posted_in(ctx: &ExecCtx, account: AccountNumber, root_key: &str) {
    let written_in = (account, root_key.to_owned());
    if !POSTED_IN.has(ctx, &written_in) {
        POSTED_IN.insert(ctx, &written_in);
    }
}
