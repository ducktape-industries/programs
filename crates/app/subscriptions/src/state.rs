//! Every table subscriptions keeps: each subscription by address and program, the last activity's
//! number, each delivery until its reply, what each subscriber refused, and the newest activity
//! each account caused, by the account and newest first.
use ::program::ProgramId;
use abi::AccountNumber;
use store::{Item, Map};

use crate::{Announcement, Newest, Undelivered};

pub const SUBSCRIBED: Map<(String, ProgramId), Vec<u8>> = Map::new("subscribed/");
pub const LAST: Item<u64> = Item::new("last");
pub const HANDING: Map<u64, (ProgramId, Announcement)> = Map::new("handing/");
pub const UNDELIVERED: Map<(ProgramId, u64), Undelivered> = Map::new("undelivered/");
pub const NEWEST: Map<u64, Newest> = Map::new("newest/");
pub const NEWEST_OF: Map<AccountNumber, u64> = Map::new("newest-of/");

pub(crate) const TABLES: &[::program::schema::Table] = &[
    SUBSCRIBED.table(),
    LAST.table(),
    HANDING.table(),
    UNDELIVERED.table(),
    NEWEST.table(),
    NEWEST_OF.table(),
];
