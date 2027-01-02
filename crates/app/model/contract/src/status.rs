use super::*;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AccountStatus {
    pub account: Account,
    pub registration: Option<u64>,
    pub label: Option<String>,
    pub as_of: u64,
    pub restricted_until: Option<u64>,
    pub refusal_until: Option<u64>,
    pub observations: Observations,
    pub last_check: Option<(u64, Reading)>,
    pub checking: bool,
    pub answered: u64,
    pub limited: u64,
}
