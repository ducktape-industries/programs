//! A login keeps its registration number while its display name changes. Only registrations that
//! predate numbering have no number. A removed name never gives its next login its old number.
use super::*;
pub(crate) use contract::AccountStatus;

pub(super) const LAST_NUMBER: Item<u64> = Item::new("last-registration");
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Generation {
    pub number: u64,
    pub added: u64,
}

pub const NUMBER: Map<Key, Generation> = Map::new("registration/");

pub(super) fn number(ctx: &QueryCtx, key: &Key) -> Result<Option<u64>, Error> {
    Ok(NUMBER.get(ctx, key)?.map(|row| row.number))
}
pub(super) const LABELS: Map<Key, String> = Map::new("display-name/");

pub fn registered(key: &Key, number: Option<u64>) -> Registered {
    Registered {
        provider: key.0.clone(),
        name: key.1.clone(),
        number,
    }
}

pub(super) fn added(ctx: &ExecCtx, key: &Key, existing: Existing<'_>) -> Result<Registered, Error> {
    let next = LAST_NUMBER
        .get(ctx)?
        .unwrap_or_default()
        .checked_add(1)
        .ok_or_else(|| wrong_state("no model registration number remains"))?;
    LAST_NUMBER.put(ctx, &next);
    NUMBER.put(
        ctx,
        key,
        &Generation {
            number: next,
            added: ctx.env().height,
        },
    );
    if let Existing::Reject(label) = existing {
        named(ctx, key, label);
    }
    Ok(registered(key, Some(next)))
}

fn named(ctx: &ExecCtx, key: &Key, label: &str) {
    let label = label.trim();
    if label.is_empty() {
        LABELS.remove(ctx, key);
        return;
    }
    LABELS.put(ctx, key, &label.to_owned());
}

pub(super) fn unknown(key: &Key) -> Error {
    not_found(format!(
        "no {} account {}: Accounts lists each by the name it was added under, which a label does not change",
        key.0, key.1
    ))
}

pub(super) fn rename(ctx: &ExecCtx, account: Registered, label: &str) -> Result<(), Error> {
    let key = account.key();
    let current = ACCOUNTS.get(ctx, &key)?.ok_or_else(|| unknown(&key))?;
    let registered = number(ctx, &key)?;
    if account.number.is_some() && registered != account.number {
        let now = registered.map_or("null".to_owned(), |number| number.to_string());
        return Err(wrong_state(format!(
            "account.number is not {} account {}'s registration, which is {now} now: send it with that number, or with none for the one that stands",
            key.0, key.1
        )));
    }
    if ctx.sender_account()? != current.owner {
        return Err(unauthorized(format!(
            "{} account {} is named by account {}, which added it. {}",
            key.0,
            key.1,
            current.owner,
            ctx.ask_account_to_sign(current.owner, "this op")?
        )));
    }
    named(ctx, &key, label);
    Ok(())
}

pub(super) fn page(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<AccountStatus>, Error> {
    let page = page.bounded(u64::from(MAX_PAGE));
    let mut off = Off::default();
    ACCOUNTS
        .range(ctx, &page)?
        .try_map(|(key, kept)| row(ctx, &mut off, key, kept))
}

pub(super) fn restricted_until(ctx: &QueryCtx, limited: Option<u64>) -> Option<u64> {
    limited.filter(|until| *until > ctx.env().time)
}

pub(super) fn row(
    ctx: &QueryCtx,
    off: &mut Off,
    key: Key,
    kept: Kept,
) -> Result<AccountStatus, Error> {
    let counts = COUNTS.get(ctx, &key)?.unwrap_or_default();
    let registration = number(ctx, &key)?;
    let label = LABELS.get(ctx, &key)?;
    let observations = readings::observations(ctx, &key)?;
    let last_check = USAGE.get(ctx, &key)?.map(|last| (last.at, last.reading));
    let checking = CHECKS
        .get(ctx, &(kept.node.clone(), key.clone()))?
        .is_some();
    let refusal = LIMITS.get(ctx, &key)?;
    let held = held(ctx, off, key, kept)?;
    let as_of = ctx.env().time;
    Ok(AccountStatus {
        account: held.account,
        registration,
        label,
        as_of,
        observations,
        last_check,
        checking,
        refusal_until: refusal.filter(|until| *until > as_of),
        restricted_until: restricted_until(ctx, held.limited),
        answered: counts.answered,
        limited: counts.limited,
    })
}
