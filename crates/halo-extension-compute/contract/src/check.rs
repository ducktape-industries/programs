//! How a CI program asked for a check's run before the `runner` trait: the shape of an op that is only
//! refused now, kept so that nobody reads another in its place.
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use forge_ci_contract::runner::CheckOffer;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Asked {
    Offered(Open<CheckOffer>),
    Withdrawn { check: u64, at: Option<String> },
}
