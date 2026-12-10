//! Who answers at a place: an account's word (`Answer`, or `AnswerFor` from the program that runs
//! it) that a person's untagged message in a resource's conversation, or one thread of it, is its
//! to take, kept until it is taken back.
use ::program::{Error, ExecCtx, QueryCtx, unauthorized};

use crate::state::{ANSWERING, seq_key};
use crate::{AccountNumber, Kind, PageRequest, PageResponse};

pub(crate) fn answer(
    ctx: &ExecCtx,
    root_key: &str,
    thread: Option<u64>,
    account: AccountNumber,
    answering: bool,
) -> Result<(), Error> {
    let key = (root_key.to_owned(), thread, account);
    if !answering {
        ANSWERING.remove(ctx, &key);
        return Ok(());
    }
    if !ANSWERING.has(ctx, &key) {
        ANSWERING.put(ctx, &key, &ctx.env().height);
    }
    Ok(())
}

pub(crate) fn run_by_sender(ctx: &ExecCtx, account: AccountNumber) -> Result<AccountNumber, Error> {
    let refused = || {
        unauthorized(format!(
            "only the program that runs account {account} answers for it"
        ))
    };
    let program = ctx.env().sending_program().map_err(|_| refused())?;
    match crate::listen::kind(ctx, account)? {
        Some(Kind::Program {
            script: Some(script),
            ..
        }) if script.calls == program => Ok(account),
        _ => Err(refused()),
    }
}

pub(crate) fn answering(
    ctx: &QueryCtx,
    root_key: &str,
    thread: Option<u64>,
    page: &PageRequest,
) -> Result<PageResponse<AccountNumber>, Error> {
    let head = (root_key.to_owned(), thread);
    let page = ANSWERING.range_of(ctx, &head, page)?;
    Ok(page.map(|(key, _)| key.2))
}

pub(crate) fn at(
    ctx: &QueryCtx,
    root_key: &str,
    thread: Option<u64>,
) -> Result<Vec<Vec<AccountNumber>>, Error> {
    let resource = seq_key(root_key);
    let mut parts = vec![(root_key.to_owned(), thread)];
    if thread.is_some() {
        parts.push((root_key.to_owned(), None));
    }
    if resource != root_key {
        parts.push((resource, None));
    }
    let mut levels = Vec::new();
    for part in parts {
        let mut said = ANSWERING.scan(ctx, ANSWERING.prefix_of(&part))?;
        said.sort_by_key(|(key, height)| (*height, key.2));
        levels.push(said.into_iter().map(|(key, _)| key.2).collect());
    }
    Ok(levels)
}
