//! A refusal belongs to the access used. The first refusal brings its renewal forward. A replacement
//! must work before a refusal can do that again; otherwise the login lapses until its ordinary renewal.
//! An account refused outright stays out until added again.
use super::*;

/// Within one registration the original and older builds' accesses precede all numbered renewals.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
pub enum Access {
    Until(u64),
    Renewal(u64),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Lapse {
    Account,
    Access(u64),
    Renewal(u64),
    Early(Access),
}

impl Lapse {
    fn of(access: Access) -> Self {
        match access {
            Access::Until(ends) => Self::Access(ends),
            Access::Renewal(number) => Self::Renewal(number),
        }
    }

    fn refused(&self) -> Option<Access> {
        match self {
            Self::Account => None,
            Self::Access(ends) => Some(Access::Until(*ends)),
            Self::Renewal(number) => Some(Access::Renewal(*number)),
            Self::Early(access) => Some(*access),
        }
    }
}

/// Until a call assigned since this renewal completes, the replacement is unproven.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Renewed {
    pub number: u64,
    unproven_since: Option<u64>,
}

pub const LAPSES: Map<Key, Lapse> = Map::new("lapse/");
pub const ACCESS: Map<Key, u64> = Map::new("access/");
pub const RENEWED: Map<Key, Renewed> = Map::new("renewed/");

pub(super) fn accepted(ctx: &ExecCtx, key: &Key, since: u64) -> Result<(), Error> {
    let accepts = |held: &Renewed| held.unproven_since.is_some_and(|first| since >= first);
    if let Some(mut held) = RENEWED.get(ctx, key)?.filter(accepts) {
        held.unproven_since = None;
        RENEWED.put(ctx, key, &held);
    }
    Ok(())
}

pub(super) fn is_renewed(ctx: &QueryCtx, key: &Key, kept: &Kept) -> Result<bool, Error> {
    Ok(kept.is_renewed(LAPSES.get(ctx, key)?.as_ref()))
}

pub(super) fn awaits_its_renewal(ctx: &QueryCtx, key: &Key) -> Result<bool, Error> {
    match LAPSES.get(ctx, key)? {
        Some(Lapse::Early(_)) => Ok(true),
        Some(Lapse::Access(_) | Lapse::Renewal(_)) => {
            let said = RENEWALS.get(ctx, key)?;
            Ok(renewals::is_under_way(said, ctx.env().time))
        }
        Some(Lapse::Account) | None => Ok(false),
    }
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
    RenewingEarly,
    IsPast,
}

pub(super) fn unrenewed(ctx: &ExecCtx, key: &Key, access: Access) -> Result<bool, Error> {
    if LAPSES.get(ctx, key)? != Some(Lapse::Early(access)) {
        return Ok(false);
    }
    LAPSES.put(ctx, key, &Lapse::of(access));
    Ok(true)
}

fn held(ctx: &QueryCtx, key: &Key) -> Result<Option<Access>, Error> {
    match RENEWED.get(ctx, key)? {
        Some(renewed) => Ok(Some(Access::Renewal(renewed.number))),
        None => Ok(ACCESS.get(ctx, key)?.map(Access::Until)),
    }
}

fn may_renew_early(ctx: &QueryCtx, key: &Key, access: Access) -> Result<bool, Error> {
    let booked = RENEWALS.get(ctx, key)?;
    let scheduled =
        renewals::is_under_way(booked, ctx.env().time) && ACCESS.get(ctx, key)?.is_some();
    if scheduled {
        return Ok(false);
    }
    match access {
        Access::Until(_) => Ok(true),
        Access::Renewal(number) => Ok(RENEWED
            .get(ctx, key)?
            .is_some_and(|held| held.number == number && held.unproven_since.is_none())),
    }
}

pub(super) fn access_refused(
    ctx: &ExecCtx,
    account: &Registered,
    why: &str,
    access: Access,
) -> Result<Refusal, Error> {
    let Some(kept) = current(ctx, account)? else {
        return Ok(Refusal::IsPast);
    };
    let key = account.key();
    let lapse = LAPSES.get(ctx, &key)?;
    if !kept.is_renewed(lapse.as_ref()) {
        return Ok(Refusal::Stands);
    }
    if held(ctx, &key)?.is_some_and(|held| held > access) {
        return Ok(Refusal::IsPast);
    }
    let refused = lapse.as_ref().and_then(Lapse::refused);
    if refused.is_none_or(|before| access > before) {
        let early = lapse.is_none() && may_renew_early(ctx, &key, access)?;
        let lapse = if early {
            Lapse::Early(access)
        } else {
            Lapse::of(access)
        };
        let state = State::Lapsed(why.to_owned());
        out(ctx, &key, kept.clone(), state, lapse)?;
        if early {
            readings::request_begun_now(ctx, &key, &kept)?;
        }
    }
    if matches!(LAPSES.get(ctx, &key)?, Some(Lapse::Early(_))) {
        return Ok(Refusal::RenewingEarly);
    }
    Ok(match awaits_its_renewal(ctx, &key)? {
        true => Refusal::IsPast,
        false => Refusal::Stands,
    })
}

pub(super) fn access_held(
    ctx: &ExecCtx,
    key: &Key,
    mut kept: Kept,
    access: Access,
    ends: u64,
) -> Result<bool, Error> {
    let previous = held(ctx, key)?;
    let lapse = LAPSES.get(ctx, key)?;
    let refused = lapse.as_ref().and_then(Lapse::refused);
    if previous.max(refused).is_some_and(|latest| access < latest) {
        return Ok(false);
    }
    if let (Access::Renewal(number), true) = (access, previous != Some(access)) {
        let unproven_since = Some(readings::renewed(ctx, key)?);
        RENEWED.put(
            ctx,
            key,
            &Renewed {
                number,
                unproven_since,
            },
        );
    }
    ACCESS.put(ctx, key, &ends);
    let is_later = refused.is_none_or(|before| access > before);
    let is_back = matches!(kept.state, State::Lapsed(_)) && is_later;
    if is_back {
        LAPSES.remove(ctx, key);
        told::ended(ctx, key)?;
        kept.state = State::Ready;
        ACCOUNTS.put(ctx, key, &kept);
        readings::request(ctx, key, &kept)?;
    }
    Ok(true)
}
