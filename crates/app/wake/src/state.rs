//! Every table wake keeps: each wake and its account's index, what each kind of wake listens on
//! while it is open (a scheduler entry, a pod's stream, a ref, change, commit check or path, a
//! program's code), and for each such key, while an event of it runs, the last wake it reaches.
use ::program::{AccountNumber, EntryId};
use abi::open::{Later, Open};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use programs_contract::Entry;
use store::{Item, Map, Set};

use crate::{Alarm, Ended, Ending, Outcome, WaitFor, WakeRow};

/// A wake as wake keeps it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub struct Kept {
    pub id: u64,
    pub account: AccountNumber,
    pub made: u64,
    pub event: WaitFor,
    pub ended: Option<Ended>,
    pub how: Later<Option<How>>,
}

/// What an end was, beside its words.
#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub struct How {
    pub outcome: Outcome,
    pub untold: Option<String>,
}

impl Kept {
    fn ending(&self) -> Option<Ending> {
        let ended = self.ended.clone()?;
        let how = self.how.0.clone();
        Some(Ending {
            height: ended.height,
            text: ended.text,
            outcome: how.as_ref().map(|how| how.outcome),
            untold: how.and_then(|how| how.untold),
        })
    }

    pub fn whole(self) -> Open<Alarm> {
        let ended = self.ending().map(Open::from);
        Open::from(Alarm {
            id: self.id,
            account: self.account,
            made: self.made,
            event: Open::from(self.event),
            ended,
        })
    }

    pub fn in_words(self) -> WakeRow {
        let ended = self.ending().map(|ending| Ended {
            height: ending.height,
            text: ending.words(),
        });
        WakeRow {
            id: self.id,
            account: self.account,
            made: self.made,
            event: self.event,
            ended,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub struct PodWatch {
    pub height: u64,
    pub time: u64,
    pub entry: Option<EntryId>,
    pub token: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub struct FileWatch {
    pub path: String,
    pub node: Option<files_contract::Node>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub struct LeftTold {
    pub height: u64,
    pub how: String,
}

pub const WAKES: Map<u64, Kept> = Map::new("wake/");
pub const BY_ACCOUNT: Set<(AccountNumber, u64)> = Set::new("account/");
pub const LAST: Item<u64> = Item::new("last");
pub const ENTRIES: Map<EntryId, u64> = Map::new("entry/");
pub const SCHEDULED: Map<u64, EntryId> = Map::new("scheduled/");
pub const PODS: Map<u64, PodWatch> = Map::new("pod/");
pub const REF_WAKES: Set<((String, String), u64)> = Set::new("ref/");
pub const WAKE_REFS: Map<u64, (String, String)> = Map::new("wake-ref/");
pub const CHANGE_WAKES: Set<((String, u64), u64)> = Set::new("change/");
pub const LISTENERS: Map<u64, u64> = Map::new("listener/");
pub const MARKS: Map<u64, Vec<u8>> = Map::new("mark/");
pub type LeftKey = (AccountNumber, Option<u64>, String, u64);
pub const LEFT_TOLD: Map<LeftKey, LeftTold> = Map::new("left-told/");
pub const FORGE_COUNT: Item<u64> = Item::new("forge-count");
pub const FILE_WAKES: Map<u64, FileWatch> = Map::new("file/");
pub const PATH_WAKES: Set<(String, u64)> = Set::new("path/");
pub type StatusKey = (String, String, Option<String>);
pub const STATUS_WAKES: Set<(StatusKey, u64)> = Set::new("status/");
pub const FIRED: Map<Vec<u8>, u64> = Map::new("fired/");
pub const FANNING: Map<Vec<u8>, u64> = Map::new("fanning/");
pub const CLEAR_WAKES: Set<((String, Option<u64>), u64)> = Set::new("clear/");
pub const CLEAR_BY: Set<((String, Option<u64>), AccountNumber, u64)> = Set::new("clear-by/");
pub const CLEAR_COUNT: Item<u64> = Item::new("clear-count");
pub const HEARD_PLACES: Map<(String, Option<u64>), String> = Map::new("heard-place/");
pub const SUBSCRIBING: Item<Option<Vec<u8>>> = Item::new("subscribing");
pub const FILE_COUNT: Item<u64> = Item::new("file-count");
pub const PROGRAM_WAKES: Map<u64, Option<Entry>> = Map::new("program/");
pub const BY_PROGRAM: Map<(String, u64), u64> = Map::new("by-program/");
pub const DECIDED: Item<u64> = Item::new("decided");
pub const HEARD_PROGRAMS: Map<String, String> = Map::new("heard-program/");
pub const HEARING: Map<u64, String> = Map::new("hearing/");
pub const TELLING: Map<u64, u64> = Map::new("telling/");
