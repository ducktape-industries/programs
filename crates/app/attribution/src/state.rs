//! Everything attribution keeps: each object's relations and the change that added each, every change,
//! when it was recorded and its indexes, the programs changes are handed to and the work one of them
//! could not take yet, who words and draws each reporter's notices, who has panels to show and who has
//! something that waits on an account, what each account asked to be alerted of and which programs it
//! keeps quiet, which of them ever told anybody aloud, and how far each account has read, sealed.
use abi::open::Later;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Item, Map, Set, Shrunk};

use notifications_contract::{KeptRead, PanelsAsk, WordsAsk};

use crate::{AccountNumber, Change, ProgramId, Reason, Relations, Strength};

pub type ObjectKey = (ProgramId, String, String);

#[derive(BorshSchema, BorshSerialize, BorshDeserialize)]
pub enum Walk {
    After(Vec<u8>),
    Done,
}

pub const SEQ: Item<u64> = Item::new("seq");
pub const CHANGES: Map<u64, Shrunk<Change>> = Map::new("change/");
pub const NOTICES: Map<(AccountNumber, u64), Strength> = Map::new("notice/");
/// By the change that took a notice back, the change that added it.
pub const ENDS: Map<u64, u64> = Map::new("ends/");
pub const RECEIVED: Map<AccountNumber, u64> = Map::new("received/");
pub const RECEIVED_ON: Map<AccountNumber, Vec<u8>> = Map::new("received-on/");

pub const OBJECTS: Map<ObjectKey, Relations> = Map::new("object/");
pub const ADDED: Map<ObjectKey, Vec<(AccountNumber, Reason, u64)>> = Map::new("added/");
/// When each block that recorded a change was made, by its height, in Unix milliseconds.
pub const TIMES: Map<u64, u64> = Map::new("time/");
pub const OF: Set<(ProgramId, String, String, u64)> = Set::new("of/");
pub const REGISTERED: Map<ProgramId, Vec<u8>> = Map::new("registered/");
/// The changes that give an agent work or take it back, told while the program that acts for it was
/// handed changes as it registered: by the trait alone does one take work from them.
pub const UNTAKEN: Set<(ProgramId, u64)> = Set::new("untaken/");
pub const WORDS: Map<ProgramId, Worder> = Map::new("words/");
pub type Worder = (ProgramId, WordsAsk, Later<bool>);
/// The programs that report by the `notifications` trait, each of which answers the `notifier`
/// trait: what it said of its queries before stands no longer.
pub const NOTIFIERS: Set<ProgramId> = Set::new("notifier/");
pub const PANELS: Map<ProgramId, PanelsAsk> = Map::new("panels/");
pub const ASKS: Map<ProgramId, PanelsAsk> = Map::new("asks/");
pub const FOLLOWS: Map<ProgramId, ProgramId> = Map::new("follows/");
pub const ALERTS: Set<(AccountNumber, ProgramId, Reason)> = Set::new("alerts/");
pub const QUIETED: Set<(AccountNumber, ProgramId)> = Set::new("quieted/");
pub const LOUD: Map<ProgramId, HasRung> = Map::new("loud/");
pub type HasRung = bool;
/// When each program rang an account of late, in Unix milliseconds: no more than one may ring it.
pub const RANG: Map<(AccountNumber, ProgramId), Vec<u64>> = Map::new("rang/");
pub const LIVE_NOTICES: Set<(AccountNumber, u64)> = Set::new("live-notice/");
pub const NOTICES_SINCE: Item<u64> = Item::new("notices-since");
pub const NOTICE_WALK: Item<Walk> = Item::new("notice-walk");

pub const READS: Map<(AccountNumber, [u8; 32]), KeptRead> = Map::new("read/");
pub const READ_AT: Map<(AccountNumber, u64), [u8; 32]> = Map::new("read-at/");
pub const READ_LAST: Map<AccountNumber, u64> = Map::new("read-last/");

pub fn newest_first(seq: u64) -> u64 {
    u64::MAX - seq
}
