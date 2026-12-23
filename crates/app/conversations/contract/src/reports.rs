use crate::{AccountNumber, Principal, Resource};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct ReportRow {
    pub number: u64,
    pub resource: Resource,
    pub seq: Option<u64>,
    pub author: Option<Principal>,
    pub text: Option<String>,
    pub note: Option<String>,
    pub by: AccountNumber,
    pub time: u64,
    pub settled: Option<Settled>,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct Settled {
    pub by: AccountNumber,
    pub time: u64,
}
