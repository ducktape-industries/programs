//! Every table subscriptions keeps: subscriptions, each delivery until its reply and what was refused, each
//! account's newest activity, for anyone and for each reader of those only some may read, and what was asked
//! of each program. A program is kept under the first id it had here, in an address too.
use ::program::ProgramId;
use abi::AccountNumber;
use store::{Item, Map, Renamed, Set};
use subscriptions_trait::Hears;

use crate::{Announcement, Newest, Tally, Undelivered};

type Reader = AccountNumber;
type Role = String;
/// What stands below a program's own address in one of its addresses, as a duck:// path writes it.
type Tail = String;

pub const SUBSCRIBED: Map<(String, ProgramId), Vec<u8>> = Map::new("subscribed/");
/// The subscriptions that hear only what anyone may read.
pub const TO_PUBLIC: Set<(String, ProgramId)> = Set::new("to-public/");
/// The subscriptions at whichever program fills a role: no program is named, so none is followed
/// here as the role passes from one to another.
pub const AT_ROLE: Map<(Role, Tail, ProgramId), Hears> = Map::new("at-role/");
pub const LAST: Item<u64> = Item::new("last");
pub const HANDING: Map<u64, (ProgramId, Announcement)> = Map::new("handing/");
pub const HANDING_TO_SOME: Set<u64> = Set::new("handing-to-some/");
pub const UNDELIVERED: Map<(ProgramId, u64), Undelivered> = Map::new("undelivered/");
pub const NEWEST: Map<u64, Newest> = Map::new("newest/");
pub const NEWEST_OF: Map<AccountNumber, u64> = Map::new("newest-of/");
pub const NEWEST_TO: Map<(Reader, AccountNumber), Newest> = Map::new("newest-to/");

pub const OPEN: Set<String> = Set::new("open/");
pub const WENT: Map<ProgramId, Tally> = Map::new("went/");

pub const NAMES: Renamed = Renamed::new("program-name/");

pub(crate) const TABLES: &[::program::schema::Table] = &[
    SUBSCRIBED.table(),
    TO_PUBLIC.table(),
    AT_ROLE.table(),
    LAST.table(),
    HANDING.table(),
    HANDING_TO_SOME.table(),
    UNDELIVERED.table(),
    NEWEST.table(),
    NEWEST_OF.table(),
    NEWEST_TO.table(),
    OPEN.table(),
    WENT.table(),
    NAMES.table(),
];
