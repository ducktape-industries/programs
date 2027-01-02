//! Call delivery and provider observations are independent: the same delivered HTTP status can mean
//! a local response, a completed use, or an interrupted stream. An attempt that sent nothing says so
//! (Unsent) and its call goes to another account; one that may have been sent fails, never asked again.
use super::*;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Attempt {
    pub call: u64,
    pub turn: u64,
    pub account: Registered,
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub enum Use {
    #[default]
    None,
    Completed,
    Unconfirmed,
    LimitUnclear,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Evidence {
    pub outcome: Use,
    pub windows: Vec<UsageWindow>,
    pub at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Report {
    Events(Vec<Event>),
    Answer(Answer, Evidence),
    End {
        events: u64,
        end: End,
        evidence: Evidence,
    },
    Limited {
        until: Option<u64>,
        evidence: Evidence,
    },
    Refused {
        why: String,
    },
    LimitedBy {
        until: Option<u64>,
        limit: Limit,
        evidence: Evidence,
    },
    RefusedAccess {
        why: String,
        ends: u64,
    },
    Unsent {
        why: String,
        gone: bool,
    },
    /// An answer's last events with its end, `events` counting them too: one op, so that its asker
    /// has heard the whole answer when the end comes.
    Completed {
        last: Vec<Event>,
        events: u64,
        output: Vec<u8>,
        evidence: Evidence,
    },
    /// The answer ended after its last whole call, all of it landed, since its asker had enough of it.
    Rested {
        evidence: Evidence,
    },
    /// A 401 on an access the node got by renewing this registration, numbered as in Renewed.
    RefusedRenewal {
        why: String,
        number: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Limit {
    pub item: Option<String>,
    pub said: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Measurement {
    pub account: Registered,
    pub since: u64,
    pub at: u64,
    pub reading: Reading,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum OriginOfReading {
    BeforeRegistrationIds,
    ProviderReply,
    Direct,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Observation {
    pub window: UsageWindow,
    pub source: OriginOfReading,
    pub at: u64,
    pub revision: u64,
    pub disputed: bool,
    pub restricts: bool,
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub enum SinceReading {
    #[default]
    NoChange,
    Used,
    Uncertain,
    UsedAndUncertain,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Observations {
    pub revision: u64,
    pub periods: Vec<Observation>,
    pub inherited_full_until: Option<u64>,
    pub needs_check: Option<u64>,
    pub last_use: Option<u64>,
    pub last_uncertain: Option<u64>,
    pub refusal_revision: Option<u64>,
    pub last_unclear_limit: Option<u64>,
    pub successful_uses: u64,
    pub refusals: u64,
}

impl Observations {
    pub fn since(&self, revision: u64) -> SinceReading {
        let used = self.last_use.is_some_and(|rev| rev > revision);
        let uncertain = self.last_uncertain.is_some_and(|rev| rev > revision);
        match (used, uncertain) {
            (false, false) => SinceReading::NoChange,
            (true, false) => SinceReading::Used,
            (false, true) => SinceReading::Uncertain,
            (true, true) => SinceReading::UsedAndUncertain,
        }
    }
}
