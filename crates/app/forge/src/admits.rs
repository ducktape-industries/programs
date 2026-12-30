//! Whether a repository admits an account, asked before the account's op is run: what the kernel
//! holds the op itself to, access' lists where a program is seated there, and ownership's policy.
use ::program::{AccountNumber, Error, QueryCtx};
use ownership_role::{Of, Owned};

use crate::ops::resource;
use crate::state::{CUSTODY, SETTINGS_CUSTODY, archived, load_repo};
use crate::{Guarded, Record, Right, repo_key, settings_key};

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
    let refusal = access_role::judge_own(ctx, account, key, |at| resource(ctx, at))?;
    Ok(refusal.is_none())
}

pub(crate) fn access(ctx: &QueryCtx, repo: &str) -> Result<[Guarded; 2], Error> {
    load_repo(ctx, repo)?;
    let push = guarded(ctx, repo, Right::Push)?;
    Ok([push, guarded(ctx, repo, Right::Settings)?])
}

/// The key a repository's right is on record by at the ownership role, and the kind of item it is there.
fn guard(ctx: &QueryCtx, repo: &str, right: Right) -> (Vec<u8>, Option<&'static str>) {
    let at = repo.to_owned();
    let has_its_own_settings = right == Right::Settings && SETTINGS_CUSTODY.has(ctx, &at);
    match has_its_own_settings {
        true => (SETTINGS_CUSTODY.key(&at), SETTINGS_CUSTODY.kind()),
        false => (CUSTODY.key(&at), CUSTODY.kind()),
    }
}

fn guarded(ctx: &QueryCtx, repo: &str, right: Right) -> Result<Guarded, Error> {
    let (key, kind) = guard(ctx, repo, right);
    let owned = ownership_role::recorded(ctx, key.clone())?;
    let record = owned.map(|Owned { owner, policy, .. }| Record {
        owner,
        policy,
        kind: kind.map(str::to_owned),
    });
    Ok(Guarded { key, record })
}

fn owned(ctx: &QueryCtx, repo: &str, account: AccountNumber, right: Right) -> Result<bool, Error> {
    let (key, _) = guard(ctx, repo, right);
    match ownership_role::recorded(ctx, key.clone())? {
        Some(_) => {
            let program = ctx.env().program.clone();
            ownership_role::lets(ctx, Of::Item { program, key }, account)
        }
        None => Ok(true),
    }
}
