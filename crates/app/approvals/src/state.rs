//! Everything approvals keeps: requests by number, the next number, each signer's open requests,
//! each asker's requests, each program's open choice by key under the first id that program had, each open vote request under its
//! target's sha256, when (ms) each request was asked, last passed on or answered since that is kept (MOVED), the link each request came from (FROM),
//! what the first signer to say so read the things its ops name as (CALLED), who handed a request on to whom (PASSED), which request each op had done ahead is for and as whom, by its message until it is answered
//! (AHEAD), which were asked by another key than a guard of an asker who has one (WITHOUT_GUARD), and each account's answers newest first, keyed (account, u64::MAX - height, u64::MAX - n).
use store::{Item, Map, Renamed, Set};

use crate::{AccountNumber, Called, PassedOn, ProgramId, Request};

pub const APPROVALS: Map<u64, Request> = Map::new("approval/");
pub const NEXT: Item<u64> = Item::new("next");
pub const WAITING: Set<(AccountNumber, u64)> = Set::new("waiting/");
pub const ASKED: Set<(AccountNumber, u64)> = Set::new("asked/");
pub const ANSWERED: Set<(AccountNumber, u64, u64)> = Set::new("answered/");
pub const MOVED: Map<u64, u64> = Map::new("moved/");
pub const FROM: Map<u64, String> = Map::new("from/");
pub const CALLED: Map<u64, Vec<Called>> = Map::new("called/");
pub const PASSED: Map<u64, Vec<PassedOn>> = Map::new("passed/");
pub const CHOICES: Map<(ProgramId, String), u64> = Map::new("choice/");
pub const VOTES: Set<(Vec<u8>, u64)> = Set::new("vote/");
pub const AHEAD: Map<u64, (u64, AccountNumber)> = Map::new("ahead/");
pub const WITHOUT_GUARD: Set<u64> = Set::new("without-guard/");
pub const NAMES: Renamed = Renamed::new("program-name/");

pub const ABOUT: Map<(String, AccountNumber), u64> = Map::new("about/");
pub const HEARS: Set<(String, AccountNumber, u64)> = Set::new("hears/");
pub const PLACES: Map<u64, Vec<(messaging_trait::Address, Option<u64>)>> = Map::new("places/");
pub const AGAIN: Map<u64, u64> = Map::new("again/");
pub const FIRST: Map<u64, u64> = Map::new("first/");
pub const LATEST: Map<u64, u64> = Map::new("latest/");
