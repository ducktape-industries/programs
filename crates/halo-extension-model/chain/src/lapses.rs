//! Why an account lapsed and what ends that. A refused account, or one its node holds no more, is out until
//! it is added again. A refused access lapses its login until its node holds a later one, and while that login
//! is being renewed the renewal decides. A lapse kept before these rows ends with the access its node says.
use super::*;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Lapse {
    Account,
    Access(u64),
}

pub const LAPSES: Map<Key, Lapse> = Map::new("lapse/");
pub const ACCESS: Map<Key, u64> = Map::new("access/");

pub(super) fn is_renewed(ctx: &QueryCtx, key: &Key, kept: &Kept) -> Result<bool, Error> {
    Ok(kept.is_renewed(LAPSES.get(ctx, key)?.as_ref()))
}

pub(super) fn awaits_its_renewal(ctx: &QueryCtx, key: &Key) -> Result<bool, Error> {
    let Some(Lapse::Access(_)) = LAPSES.get(ctx, key)? else {
        return Ok(false);
    };
    let said = RENEWALS.get(ctx, key)?;
    Ok(renewals::is_under_way(said, ctx.env().time))
}

pub(super) fn current(ctx: &QueryCtx, account: &Registered) -> Result<Option<Kept>, Error> {
    let key = account.key();
    if number(ctx, &key)? != account.number {
        return Ok(None);
    }
    ACCOUNTS.get(ctx, &key)
}

fn out(ctx: &ExecCtx, key: &Key, mut kept: Kept, state: State, lapse: Lapse) -> Result<(), Error> {
    kept.state = state;
    ACCOUNTS.put(ctx, key, &kept);
    LAPSES.put(ctx, key, &lapse);
    UNREACHED.remove(ctx, key);
    tell_its_owner(ctx, key)
}

/// Its owner is told once nothing but them brings the account back.
pub(super) fn tell_its_owner(ctx: &ExecCtx, key: &Key) -> Result<(), Error> {
    let kept = ACCOUNTS.get(ctx, key)?;
    let out = kept.filter(|kept| matches!(kept.state, State::Lapsed(_) | State::Failed(_)));
    match out {
        Some(kept) if !awaits_its_renewal(ctx, key)? => told::out_of_use(ctx, key, kept.owner),
        _ => Ok(()),
    }
}

fn until_added_again(ctx: &ExecCtx, account: &Registered, state: State) -> Result<(), Error> {
    let Some(kept) = current(ctx, account)? else {
        return Ok(());
    };
    let key = account.key();
    CHECKS.remove(ctx, &(kept.node.clone(), key.clone()));
    RENEWALS.remove(ctx, &key);
    out(ctx, &key, kept, state, Lapse::Account)
}

pub(super) fn account_refused(ctx: &ExecCtx, account: &Registered, why: &str) -> Result<(), Error> {
    until_added_again(ctx, account, State::Lapsed(why.to_owned()))
}

pub(super) fn account_gone(ctx: &ExecCtx, account: &Registered, why: &str) -> Result<(), Error> {
    until_added_again(ctx, account, State::Failed(why.to_owned()))
}

pub(super) enum Refusal {
    Stands,
    IsPast,
}

pub(super) fn access_refused(
    ctx: &ExecCtx,
    account: &Registered,
    why: &str,
    ends: u64,
) -> Result<Refusal, Error> {
    let Some(kept) = current(ctx, account)? else {
        return Ok(Refusal::IsPast);
    };
    let key = account.key();
    if !is_renewed(ctx, &key, &kept)? {
        return Ok(Refusal::Stands);
    }
    if ACCESS.get(ctx, &key)?.is_some_and(|held| held > ends) {
        return Ok(Refusal::IsPast);
    }
    let refused = match LAPSES.get(ctx, &key)? {
        Some(Lapse::Access(before)) => before.max(ends),
        _ => ends,
    };
    let state = State::Lapsed(why.to_owned());
    out(ctx, &key, kept, state, Lapse::Access(refused))?;
    Ok(match awaits_its_renewal(ctx, &key)? {
        true => Refusal::IsPast,
        false => Refusal::Stands,
    })
}

pub(super) fn access_held(
    ctx: &ExecCtx,
    key: &Key,
    mut kept: Kept,
    ends: u64,
) -> Result<(), Error> {
    ACCESS.put(ctx, key, &ends);
    let is_later = match LAPSES.get(ctx, key)? {
        Some(Lapse::Access(refused)) => ends > refused,
        _ => true,
    };
    let is_back = matches!(kept.state, State::Lapsed(_)) && is_later;
    if !is_back {
        return Ok(());
    }
    LAPSES.remove(ctx, key);
    told::ended(ctx, key)?;
    kept.state = State::Ready;
    ACCOUNTS.put(ctx, key, &kept);
    readings::request(ctx, key, &kept)
}
