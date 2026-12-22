//! Everything approvals keeps: requests by number, the next number, each signer's open requests,
//! each asker's requests, each program's open choice by key, and each account's answers newest
//! first, keyed (account, u64::MAX - answer height, u64::MAX - request number). MOVED is when (ms)
//! each request was asked or last answered, and holds none that did neither since it is kept.
use store::{Item, Map, Set};

use crate::{AccountNumber, Approval, ProgramId};

pub const APPROVALS: Map<u64, Approval> = Map::new("approval/");
pub const NEXT: Item<u64> = Item::new("next");
pub const WAITING: Set<(AccountNumber, u64)> = Set::new("waiting/");
pub const ASKED: Set<(AccountNumber, u64)> = Set::new("asked/");
pub const ANSWERED: Set<(AccountNumber, u64, u64)> = Set::new("answered/");
pub const MOVED: Map<u64, u64> = Map::new("moved/");
pub const CHOICES: Map<(ProgramId, String), u64> = Map::new("choice/");
