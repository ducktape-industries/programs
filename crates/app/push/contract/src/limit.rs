//! How much each linked network sends through this network's relay, and the most it may send a day: what
//! the relay asks before each batch, what it tells of each network afterwards, and what a person reads.
use std::collections::BTreeMap;
use std::ops::AddAssign;

use abi::NetworkId;
use abi::carrier::crosspond::LinkId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::Authority;

pub const DAY_MS: u64 = 86_400_000;
pub const LIMIT_REACHED_HEADER: &str = "push-limit-reached";

/// What the relay counted of a network's wakes, those that show nothing among them: how many it handed
/// on, how many of those went nowhere though no device was gone, and how many it kept back past the limit.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct Counted {
    pub sent: u64,
    pub failed: u64,
    pub kept_back: u64,
}

impl Counted {
    pub fn beyond(self, earlier: Counted) -> Counted {
        Counted {
            sent: self.sent.saturating_sub(earlier.sent),
            failed: self.failed.saturating_sub(earlier.failed),
            kept_back: self.kept_back.saturating_sub(earlier.kept_back),
        }
    }
}

impl AddAssign for Counted {
    fn add_assign(&mut self, more: Counted) {
        self.sent += more.sent;
        self.failed += more.failed;
        self.kept_back += more.kept_back;
    }
}

/// The most wakes of a day: what holds for every linked network, and for each that has a number of its own.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Limits {
    pub for_all: Option<u64>,
    pub of_one: BTreeMap<NetworkId, u64>,
}

impl Limits {
    pub fn on(&self, network: &NetworkId) -> Option<u64> {
        self.of_one.get(network).copied().or(self.for_all)
    }
}

/// What the relay reads before it takes a batch: who sends, the most wakes of a day where there is a
/// limit, the day of this network's newest block, in UTC from 1970, and what it told of that day so far.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct MaySend {
    pub sender: Option<Authority>,
    pub a_day: Option<u64>,
    pub day: u64,
    pub counted: Counted,
}

/// What the relay says beside its receipt, in `LIMIT_REACHED_HEADER`, to a network that sent as many as it
/// may a day: no more of it reach a phone before this day, in UTC from 1970, is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct LimitReached {
    pub day: u64,
    pub a_day: u64,
}

impl LimitReached {
    pub fn header_value(&self) -> String {
        format!("{} {}", self.day, self.a_day)
    }

    pub fn read(value: &str) -> Option<Self> {
        let (day, a_day) = value.split_once(' ')?;
        Some(Self {
            day: day.parse().ok()?,
            a_day: a_day.parse().ok()?,
        })
    }
}

/// What the relay counted of a link's network from the start of a day, so telling it again adds nothing.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Tallied {
    pub link: LinkId,
    pub day: u64,
    pub counted: Counted,
}

/// What a network sent through this network's relay, whichever links it had: the one it sent over last,
/// what it is called here, all of it, and the newest days it sent on by their number since 1970.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SentBy {
    pub network: NetworkId,
    pub link: LinkId,
    pub name: Option<String>,
    pub total: Counted,
    pub days: BTreeMap<u64, Counted>,
}
