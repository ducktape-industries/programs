//! Every table subscriptions keeps: each subscription, each delivery until its reply, what each
//! subscriber refused, and each account's newest activity, for anyone and for each reader of those only
//! some may read. A program is kept under the first id it had here, in an address too.
use ::program::ProgramId;
use abi::AccountNumber;
use store::{Item, Map, Renamed, Set};

use crate::{Announcement, Newest, Undelivered};

type Reader = AccountNumber;

pub const SUBSCRIBED: Map<(String, ProgramId), Vec<u8>> = Map::new("subscribed/");
/// The subscriptions that hear only what anyone may read.
pub const TO_PUBLIC: Set<(String, ProgramId)> = Set::new("to-public/");
pub const LAST: Item<u64> = Item::new("last");
pub const HANDING: Map<u64, (ProgramId, Announcement)> = Map::new("handing/");
pub const HANDING_TO_SOME: Set<u64> = Set::new("handing-to-some/");
pub const UNDELIVERED: Map<(ProgramId, u64), Undelivered> = Map::new("undelivered/");
pub const NEWEST: Map<u64, Newest> = Map::new("newest/");
pub const NEWEST_OF: Map<AccountNumber, u64> = Map::new("newest-of/");
pub const NEWEST_TO: Map<(Reader, AccountNumber), Newest> = Map::new("newest-to/");

pub const NAMES: Renamed = Renamed::new("program-name/");

pub(crate) const TABLES: &[::program::schema::Table] = &[
    SUBSCRIBED.table(),
    TO_PUBLIC.table(),
    LAST.table(),
    HANDING.table(),
    HANDING_TO_SOME.table(),
    UNDELIVERED.table(),
    NEWEST.table(),
    NEWEST_OF.table(),
    NEWEST_TO.table(),
    NAMES.table(),
];
