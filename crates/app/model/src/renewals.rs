//! When each login's access is renewed: its node says which access it holds and the moment, and model
//! asks that node to check the login in the first block past it, so no node watches blocks for one. A
//! login has no moment kept from then until its node says the next: that is its renewal under way.
use super::*;

pub const RENEWALS: Map<Key, u64> = Map::new("renewal/");

pub fn is_under_way(said: Option<u64>, now: u64) -> bool {
    said.is_none_or(|at| at <= now)
}

fn said_by_its_node(ctx: &ExecCtx, account: &Registered) -> Result<Option<Kept>, Error> {
    let key = account.key();
    let Some(kept) = lapses::current(ctx, account)? else {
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

pub(super) enum Announcement {
    Held(Access),
    Unrenewed(Access),
}

pub(super) async fn said(
    ctx: &Ctx,
    account: Registered,
    announcement: Announcement,
    ends: u64,
    at: u64,
) -> Result<(), Error> {
    let Some(kept) = said_by_its_node(ctx, &account)? else {
        return Ok(());
    };
    let key = account.key();
    if !lapses::is_renewed(ctx, &key, &kept)? {
        return Ok(());
    }
    let access = match announcement {
        Announcement::Held(access) => access,
        Announcement::Unrenewed(access) if lapses::unrenewed(ctx, &key, access)? => access,
        Announcement::Unrenewed(_) => return Ok(()),
    };
    let had_lapsed = kept.state != State::Ready;
    if !lapses::access_held(ctx, &key, kept, access, ends)? {
        return Ok(());
    }
    if RENEWALS.get(ctx, &key)? != Some(at) {
        RENEWALS.put(ctx, &key, &at);
        let program = ctx.env().program.clone();
        ctx.schedule_at(at, program, &Op::Renew { account, at })
            .await?;
    }
    lapses::tell_its_owner(ctx, &key)?;
    match had_lapsed {
        true => unroutable(ctx, &key.0).await,
        false => Ok(()),
    }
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
    let Some(kept) = lapses::current(ctx, &account)? else {
        return Ok(());
    };
    RENEWALS.remove(ctx, &key);
    readings::request_begun_now(ctx, &key, &kept)
}

pub(super) async fn refused(ctx: &Ctx, account: Registered, why: String) -> Result<(), Error> {
    if said_by_its_node(ctx, &account)?.is_none() {
        return Ok(());
    }
    lapses::account_refused(ctx, &account, &why)?;
    unroutable(ctx, &account.provider).await
}
