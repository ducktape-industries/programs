//! What earlier versions left waiting for an end: a value on its way to a vault, by its number, and
//! an ask for a value.
use borsh::BorshSerialize;

#[derive(BorshSerialize)]
pub(crate) enum Work {
    Value(u64),
    Ask(u64),
}
