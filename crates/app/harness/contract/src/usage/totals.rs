//! All there has been of each model, and of each tool, since harness began to count it.
use std::collections::BTreeMap;

use abi::open::Later;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::Usage;

/// How often a model was asked and what came of it, all told: each of these only grows. `failed` are the
/// asks that brought no answer, each try counted, and `took_us` how long the `timed` answers took together.
/// `took` says how many of those took how long, by the buckets of `abi::spread`.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AskedOfAModel {
    pub answers: u64,
    pub failed: u64,
    pub usage: Usage,
    pub timed: u64,
    pub took_us: u64,
    pub took: Later<BTreeMap<u16, u64>>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct UsageTotal {
    pub model: String,
    pub asked: AskedOfAModel,
}

/// How many calls of a tool ended, and how many of those `failed`, all told: each of these only grows.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CallsOfATool {
    pub ended: u64,
    pub failed: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ToolTotal {
    pub tool: String,
    pub calls: CallsOfATool,
}

/// Where the time of the answers went that came with a pace (model-wire's `pace`), all told: each of
/// these only grows. Together they took `first_us` until each began and `written_us` from there
/// to their end, both by the clock of the computer that received them, and `ours_us` beyond that, waiting
/// for an account, on the way to that computer and back into a block. `output` is the tokens they wrote.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Paced {
    pub answers: u64,
    pub first_us: u64,
    pub written_us: u64,
    pub ours_us: u64,
    pub output: u64,
    pub spread: Later<PacedSpread>,
}

/// How many were how large, by the buckets of `abi::spread`: in `first` the answers by the time until each
/// began, in `token` the tokens by the time one took in its answer, in `ours` the answers by the time beyond.
/// Each adds up to what its sum above is divided by for a mean: `answers`, `output` and `answers`.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PacedSpread {
    pub first: BTreeMap<u16, u64>,
    pub token: BTreeMap<u16, u64>,
    pub ours: BTreeMap<u16, u64>,
}

/// `of` is a model and the computer that received its answers, by the key it is a member of the network
/// with in hex, its node's, or its halo's where it runs no node, with a space between.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct UsagePace {
    pub of: String,
    pub paced: Paced,
}
