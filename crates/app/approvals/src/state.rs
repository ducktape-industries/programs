//! Everything approvals keeps: requests by number, the next number, each signer's open requests,
//! each asker's requests, each program's open choice by key, and each account's answers newest
//! first, keyed (account, u64::MAX - answer height, u64::MAX - request number). MOVED is when (ms)
//! each request was asked or last answered, and holds none that did neither since it is kept.
pub(crate) use approvals_contract::{ANSWERED, APPROVALS, ASKED, MOVED, WAITING};
use store::{Item, Map};

use crate::ProgramId;

pub const NEXT: Item<u64> = Item::new("next");
pub const CHOICES: Map<(ProgramId, String), u64> = Map::new("choice/");
