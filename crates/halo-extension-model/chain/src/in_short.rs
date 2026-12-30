//! How much of each account is left, by the window it runs out of first, and each account in one line of
//! plain values, which is what a figure of the accounts is read from.
use ::program::{Error, QueryCtx};
use abi::open::{Later, Open};
use contract::usage::{FULL_IN_MILLIONTHS, account_wide};
use contract::{AccountInShort, Standing};
use store::{PageRequest, PageRows};

use crate::status::{self, AccountStatus};
use crate::{Account, State, UsageWindow, attempts};

/// How much of an account is left, in millionths, and when it is full again.
#[derive(Clone, Copy)]
pub(super) struct Left {
    pub part: u32,
    pub fills: Option<u64>,
}

pub(super) fn left<'a>(
    windows: impl Iterator<Item = &'a UsageWindow>,
    restricted_until: Option<u64>,
    now: u64,
) -> Option<Left> {
    let used = |window: &UsageWindow| match window.reset {
        reset if reset > 0 && reset <= now => 0,
        _ => window.used.min(FULL_IN_MILLIONTHS),
    };
    let fullest = windows
        .filter(|window| account_wide(window))
        .max_by_key(|window| (used(window), window.reset));
    let known = |at: u64| Some(at).filter(|at| *at > now && *at < u64::MAX);
    match (restricted_until, fullest) {
        (Some(until), _) => Some(Left {
            part: 0,
            fills: known(until),
        }),
        (None, None) => None,
        (None, Some(window)) => Some(Left {
            part: u32::try_from(FULL_IN_MILLIONTHS - used(window)).unwrap_or_default(),
            fills: known(window.reset).filter(|_| used(window) > 0),
        }),
    }
}

fn in_short(ctx: &QueryCtx, status: AccountStatus) -> Result<AccountInShort, Error> {
    let Account { provider, name, .. } = &status.account;
    let open_since = attempts::open_since(ctx, &(provider.clone(), name.clone()))?;
    let state = match (&status.account.state, status.restricted_until) {
        (State::Waiting, _) => Standing::Waiting,
        (State::Ready, None) => Standing::Ready,
        (State::Ready, Some(_)) => Standing::Full,
        (State::Lapsed(_), _) => Standing::Lapsed,
        (State::Failed(_), _) => Standing::Failed,
    };
    let is_ready = status.account.state == State::Ready;
    let windows = status.observations.periods.iter().map(|seen| &seen.window);
    let left = left(windows, status.restricted_until, status.as_of).filter(|_| is_ready);
    Ok(AccountInShort {
        account: format!("{provider}/{name}"),
        state,
        used: left.map(|left| FULL_IN_MILLIONTHS - u64::from(left.part)),
        fills: left.and_then(|left| left.fills),
        answered: status.answered,
        limited: status.limited,
        open_since: Later(open_since),
    })
}

pub(super) fn page(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageRows<Open<AccountInShort>>, Error> {
    let accounts = status::page(ctx, page)?;
    let accounts = accounts.try_map(|status| Ok(Open::of(&in_short(ctx, status)?)));
    accounts.map(PageRows::from)
}
