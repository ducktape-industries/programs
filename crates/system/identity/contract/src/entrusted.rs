//! What a person let others do as them, as its rows and the program's own screen tell it.
use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_role::NamedOp;

/// Whom a person entrusts an op to.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
pub enum Holder {
    /// A person's account or an agent's, of this network.
    Account(AccountNumber),
    /// Each member of the group that owns the network, as it is when they act.
    Owners,
}

/// One op `account` entrusted to `to`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Entrusted {
    pub account: AccountNumber,
    pub to: Holder,
    pub op: NamedOp,
    pub since: u64,
    /// Whether it may be used now. An account that is stopped, or that came under another person
    /// since, may not use it.
    pub stands: bool,
}

/// Whose requests a person agreed to ahead: those they named, and nobody else's.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AgreedAhead {
    pub others: Vec<AgreedWith>,
    pub since: u64,
}

/// An account whose requests a person agreed to ahead.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AgreedWith {
    pub account: AccountNumber,
    /// Whether it counts now. An account that is stopped doesn't, nor does an agent that came under
    /// somebody else since.
    pub stands: bool,
    /// The person, or another account they named, that this one is an agent under: the last one up.
    pub under: Option<AccountNumber>,
}
