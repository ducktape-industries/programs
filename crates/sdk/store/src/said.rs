//! The link_said contract: what has been said of the thing a duck:// link names, as its own program
//! keeps it for people, newest first and a page at a time.
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};

use crate::{PageRequest, PageResponse};

pub const QUERY: &str = "link_said";

/// One link path, decoded, and the page of what was said of what it names.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct LinkSaid {
    pub path: Vec<String>,
    pub page: PageRequest,
}

/// One line said of it: who wrote it, when (ms), and where it stands among all that happened to it, counted from 0.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
)]
pub struct Line {
    pub seq: u64,
    pub by: u64,
    pub time: u64,
    pub text: String,
}

pub type Said = PageResponse<Open<Line>>;
