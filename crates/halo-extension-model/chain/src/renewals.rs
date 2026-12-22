//! When each login's access is renewed: its node says the moment, and model asks that node to check
//! the login in the first block past it, so no node watches blocks for one.
use super::*;

pub const RENEWALS: Map<Key, u64> = Map::new("renewal/");

fn said_by_its_node(ctx: &ExecCtx, account: &Registered) -> Result<Option<Kept>, Error> {
    let key = account.key();
    let held = ACCOUNTS.get(ctx, &key)?;
    let current = number(ctx, &key)? == account.number;
    let Some(kept) = held.filter(|_| current) else {
        return Ok(None);
    };
    if ctx.env().signer()? != kept.node {
        return Err(unauthorized(format!(
            "{} account {} is said of by its node alone",
            key.0, key.1
        )));
    }
    Ok(Some(kept))
}

pub(super) async fn said(ctx: &Ctx, account: Registered, at: u64) -> Result<(), Error> {
    if said_by_its_node(ctx, &account)?.is_none() {
        return Ok(());
    }
    if RENEWALS.get(ctx, &account.key())? == Some(at) {
        return Ok(());
    }
    RENEWALS.put(ctx, &account.key(), &at);
    let program = ctx.env().program.clone();
    ctx.schedule_at(at, program, &Op::Renew { account, at })
        .await?;
    Ok(())
}

pub(super) fn due(ctx: &ExecCtx, account: Registered, at: u64) -> Result<(), Error> {
    let env = ctx.env();
    let scheduled = matches!(env.cause, Cause::Scheduled { .. });
    let by_itself = env.sending_program().is_ok_and(|by| by == env.program);
    if !(scheduled && by_itself) {
        return Err(unauthorized("a renewal comes due in model's own run alone"));
    }
    let key = account.key();
    if RENEWALS.get(ctx, &key)? != Some(at) {
        return Ok(());
    }
    RENEWALS.remove(ctx, &key);
    let held = ACCOUNTS.get(ctx, &key)?;
    let current = number(ctx, &key)? == account.number;
    let Some(kept) = held.filter(|_| current) else {
        return Ok(());
    };
    readings::request_begun_now(ctx, &key, &kept)
}

pub(super) async fn refused(ctx: &Ctx, account: Registered, why: String) -> Result<(), Error> {
    if said_by_its_node(ctx, &account)?.is_none() {
        return Ok(());
    }
    attempts::lapsed(ctx, &account, &why)?;
    unroutable(ctx, &account.provider).await
}
