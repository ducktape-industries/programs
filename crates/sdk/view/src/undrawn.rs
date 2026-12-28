//! State a view hands to new code and no draw of its own reads, such as where the host moved a list
//! to: `#[serde(with = "view::undrawn")]` on a field, or [`serialize`] within a serde the view writes
//! itself. It goes in the snapshot, and it moves without `cx.notify()`: what holds a state that moved
//! to a notify, and a draw to moving none, passes over it.
use std::cell::Cell;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

thread_local! {
    static PASSED_OVER: Cell<bool> = const { Cell::new(false) };
}

pub fn serialize<T: Serialize, S: Serializer>(value: &T, s: S) -> Result<S::Ok, S::Error> {
    match PASSED_OVER.get() {
        true => s.serialize_unit(),
        false => value.serialize(s),
    }
}

pub fn deserialize<'de, T: Deserialize<'de>, D: Deserializer<'de>>(d: D) -> Result<T, D::Error> {
    T::deserialize(d)
}

#[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
pub(crate) fn passed_over<R>(encode: impl FnOnce() -> R) -> R {
    let outer = PASSED_OVER.replace(true);
    let encoded = encode();
    PASSED_OVER.set(outer);
    encoded
}
