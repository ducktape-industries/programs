//! The time openmls reads: what the embedding last set with `set_now`, else the system clock. A
//! wasm32 host without a system clock sets it before each step.
use std::cell::Cell;
use std::time::SystemTime;

thread_local! {
    static NOW: Cell<Option<SystemTime>> = const { Cell::new(None) };
}

/// Sets the time openmls reads on this thread until the next call.
pub fn set_now(now: SystemTime) {
    NOW.with(|held| held.set(Some(now)));
}

pub(crate) fn now() -> SystemTime {
    NOW.with(|held| held.get()).unwrap_or_else(SystemTime::now)
}
