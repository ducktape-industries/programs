//! All there has been of each model since harness began to count it.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::Usage;

/// How often a model was asked and what came of it, all told: each of these only grows. `failed` are the
/// asks that brought no answer, each try counted, and `took_us` how long the `timed` answers took together.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct AskedOfAModel {
    pub answers: u64,
    pub failed: u64,
    pub usage: Usage,
    pub timed: u64,
    pub took_us: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct UsageTotal {
    pub model: String,
    pub asked: AskedOfAModel,
}
