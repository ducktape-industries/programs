//! What the program at the role `mls` says of the accounts' own keys, asked each time an answer rests on
//! it: which version is an account's now, and what became of one that a copy is sealed to.
use std::collections::BTreeMap;

use ::program::{AccountNumber, Error, ProgramId, QueryCtx, unexpected_reply};
use mls_contract::{MOST_ASKED, Query, ROLE, Reply, Stand};

use crate::SCHEME;

fn ask<T>(
    ctx: &QueryCtx,
    asked: &Query,
    read: impl FnOnce(&ProgramId, Reply) -> Result<T, Error>,
) -> Result<T, Error> {
    let mls = ctx.env().role(ROLE)?.clone();
    let reply = ctx.query::<Query, Reply>(&mls, asked)?;
    read(&mls, reply)
}

pub(crate) fn live(
    ctx: &QueryCtx,
    accounts: &[AccountNumber],
) -> Result<BTreeMap<AccountNumber, u32>, Error> {
    let mut live = BTreeMap::new();
    for asked in accounts.chunks(MOST_ASKED) {
        let query = Query::Keys {
            accounts: asked.to_vec(),
        };
        let keys = ask(ctx, &query, |mls, reply| match reply {
            Reply::Keys(keys) if keys.len() == asked.len() => Ok(keys),
            other => Err(unexpected_reply(mls, "Keys", &other)),
        })?;
        for (account, key) in asked.iter().zip(keys) {
            if let Some(key) = key.filter(|key| key.scheme == SCHEME) {
                live.insert(*account, key.version);
            }
        }
    }
    Ok(live)
}

pub(crate) fn stand(
    ctx: &QueryCtx,
    versions: Vec<(AccountNumber, u32)>,
) -> Result<Vec<Stand>, Error> {
    let many = versions.len();
    let query = Query::Stand { keys: versions };
    ask(ctx, &query, |mls, reply| match reply {
        Reply::Stand(stand) if stand.len() == many => Ok(stand),
        other => Err(unexpected_reply(mls, "Stand", &other)),
    })
}
