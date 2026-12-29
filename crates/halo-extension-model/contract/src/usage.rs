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
