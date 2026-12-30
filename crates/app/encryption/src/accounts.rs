//! What the program at the role `mls` says of the accounts' own keys, asked each time an answer rests on
//! it: which version is an account's now, and what became of one that a copy is sealed to.
use std::collections::BTreeMap;

use ::program::{AccountNumber, Error, QueryCtx, unexpected_reply};
use mls_role::{MOST_ASKED, ROLE, Stand, ask};

use crate::SCHEME;

fn each<T: std::fmt::Debug>(
    ctx: &QueryCtx,
    asked: &'static str,
    of: usize,
    answered: Vec<T>,
) -> Result<Vec<T>, Error> {
    match answered.len() == of {
        true => Ok(answered),
        false => Err(unexpected_reply(ctx.env().role(ROLE)?, asked, &answered)),
    }
}

pub(crate) fn live(
    ctx: &QueryCtx,
    accounts: &[AccountNumber],
) -> Result<BTreeMap<AccountNumber, u32>, Error> {
    let mut live = BTreeMap::new();
    for asked in accounts.chunks(MOST_ASKED) {
        let accounts = asked.to_vec();
        let keys = each(
            ctx,
            "Keys",
            asked.len(),
            ctx.ask_role(ask::Keys { accounts })?,
        )?;
        for (account, key) in asked.iter().zip(keys) {
            if let Some(key) = key.filter(|key| key.scheme == SCHEME) {
                live.insert(*account, key.version);
            }
        }
    }
    Ok(live)
}

pub(crate) fn stand(ctx: &QueryCtx, keys: Vec<(AccountNumber, u32)>) -> Result<Vec<Stand>, Error> {
    each(ctx, "Stand", keys.len(), ctx.ask_role(ask::Stand { keys })?)
}
