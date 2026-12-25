//! Whether a repository admits an account, asked before the account's op is run: what the kernel
//! holds the op itself to, access' lists where a program is seated there, and ownership's policy.
use ::program::{AccountNumber, Error, QueryCtx, unexpected_reply};

use crate::ops::resource;
use crate::state::{CUSTODY, SETTINGS_CUSTODY, archived, load_repo};
use crate::{Guarded, Right, repo_key, settings_key};

pub(crate) fn admits(
    ctx: &QueryCtx,
    repo: &str,
    account: AccountNumber,
    right: Right,
) -> Result<bool, Error> {
    load_repo(ctx, repo)?;
    if archived(ctx, repo) {
        return Ok(false);
    }
    Ok(judged(ctx, repo, account, right)? && owned(ctx, repo, account, right)?)
}

fn judged(ctx: &QueryCtx, repo: &str, account: AccountNumber, right: Right) -> Result<bool, Error> {
    let key = match right {
        Right::Push => repo_key(repo),
        Right::Settings => settings_key(repo),
    };
    let refusal = access_contract::judge_own(ctx, account, key, |at| resource(ctx, at))?;
    Ok(refusal.is_none())
}

pub(crate) fn access(ctx: &QueryCtx, repo: &str) -> Result<[Guarded; 2], Error> {
    load_repo(ctx, repo)?;
    let push = guarded(ctx, repo, Right::Push)?;
    Ok([push, guarded(ctx, repo, Right::Settings)?])
}

fn guarded(ctx: &QueryCtx, repo: &str, right: Right) -> Result<Guarded, Error> {
    use ownership_contract::{Query, Reply};
    let at = repo.to_owned();
    let has_its_own_settings = right == Right::Settings && SETTINGS_CUSTODY.has(ctx, &at);
    let key = match has_its_own_settings {
        true => SETTINGS_CUSTODY.key(&at),
        false => CUSTODY.key(&at),
    };
    let Some(ownership) = ctx.env().roles.get(abi::role::OWNERSHIP).cloned() else {
        return Ok(Guarded { key, record: None });
    };
    let asked = Query::Record {
        program: ctx.env().program.clone(),
        key: key.clone(),
    };
    match ctx.query::<Query, Reply>(&ownership, &asked)? {
        Reply::Record(record) => Ok(Guarded { key, record }),
        other => Err(unexpected_reply(&ownership, "Record", &other)),
    }
}

fn owned(ctx: &QueryCtx, repo: &str, account: AccountNumber, right: Right) -> Result<bool, Error> {
    use ownership_contract::{Query, Reply};
    let Some(record) = guarded(ctx, repo, right)?.record else {
        return Ok(true);
    };
    let ownership = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let asked = Query::Admits {
        policy: record.policy,
        account,
    };
    match ctx.query::<Query, Reply>(&ownership, &asked)? {
        Reply::Admits(admitted) => Ok(admitted),
        other => Err(unexpected_reply(&ownership, "Admits", &other)),
    }
}
