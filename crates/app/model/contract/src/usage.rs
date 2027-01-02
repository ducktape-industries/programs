//! What a provider says of an account's limits, as model keeps it: a window named by its length covers
//! all the account asks, one named by its length and a part covers that part, and any other is kept
//! under its provider's own name. The program that adapts the provider reads them (`model-adapter`).
use model_adapter_trait::usage::is_timed;
pub use model_adapter_trait::usage::{FULL as FULL_IN_MILLIONTHS, minutes_of};

use crate::UsageWindow;

pub fn identified(window: &UsageWindow) -> bool {
    is_timed(&window.name)
}

pub fn account_wide(window: &UsageWindow) -> bool {
    minutes_of(&window.name).is_some()
}

pub fn spent(window: &UsageWindow) -> bool {
    window.used >= FULL_IN_MILLIONTHS
}

/// It was reset since it was read, so what it says is used is used no more.
pub fn has_reset(window: &UsageWindow, now: u64) -> bool {
    window.reset != 0 && window.reset <= now
}

/// How much of an account is left, in millionths, and when it is full again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Left {
    pub part: u32,
    pub fills: Option<u64>,
}

fn used(window: &UsageWindow, now: u64) -> u64 {
    match has_reset(window, now) {
        true => 0,
        false => window.used.min(FULL_IN_MILLIONTHS),
    }
}

/// Which of these windows limits the account as a whole first.
pub fn fullest<'a>(
    windows: impl Iterator<Item = &'a UsageWindow>,
    now: u64,
) -> Option<&'a UsageWindow> {
    windows
        .filter(|window| account_wide(window))
        .max_by_key(|window| (used(window, now), window.reset))
}

/// By the window it runs out of first, and nothing while it is refused `restricted_until`; none where no
/// window that holds for all its calls was read.
pub fn left<'a>(
    windows: impl Iterator<Item = &'a UsageWindow>,
    restricted_until: Option<u64>,
    now: u64,
) -> Option<Left> {
    let fullest = fullest(windows, now);
    let known = |at: u64| Some(at).filter(|at| *at > now && *at < u64::MAX);
    match (restricted_until, fullest) {
        (Some(until), _) => Some(Left {
            part: 0,
            fills: known(until),
        }),
        (None, None) => None,
        (None, Some(window)) => Some(Left {
            part: u32::try_from(FULL_IN_MILLIONTHS - used(window, now)).unwrap_or_default(),
            fills: known(window.reset).filter(|_| used(window, now) > 0),
        }),
    }
}

pub fn full_until(windows: &[UsageWindow], now: u64) -> Option<u64> {
    windows
        .iter()
        .filter(|window| account_wide(window))
        .filter(|window| spent(window))
        .map(|window| match window.reset {
            0 => u64::MAX,
            reset => reset,
        })
        .filter(|reset| *reset > now)
        .max()
}

pub fn refused_until(windows: &[UsageWindow], now: u64) -> Option<u64> {
    let any_spent = windows
        .iter()
        .filter(|window| spent(window))
        .map(|window| window.reset)
        .filter(|reset| *reset > now)
        .max();
    full_until(windows, now).or(any_spent)
}

/// As many windows as a node reports at once, those named by their length before any other.
pub fn reported(mut windows: Vec<UsageWindow>) -> Vec<UsageWindow> {
    let page = abi::role::halo::MAX_PAGE as usize;
    if windows.len() > page {
        windows.sort_by_key(|window| !identified(window));
        windows.truncate(page);
    }
    windows
}

#[cfg(test)]
mod tests;
