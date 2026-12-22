//! Every table subscriptions keeps: each subscription by address and program, the last activity's
//! number, each delivery until its reply, and what each subscriber refused.
use ::program::ProgramId;
use store::{Item, Map};

use crate::{Announcement, Undelivered};

pub const SUBSCRIBED: Map<(String, ProgramId), Vec<u8>> = Map::new("subscribed/");
pub const LAST: Item<u64> = Item::new("last");
pub const HANDING: Map<u64, (ProgramId, Announcement)> = Map::new("handing/");
pub const UNDELIVERED: Map<(ProgramId, u64), Undelivered> = Map::new("undelivered/");

pub(crate) const TABLES: &[::program::schema::Table] = &[
    SUBSCRIBED.table(),
    LAST.table(),
    HANDING.table(),
    UNDELIVERED.table(),
];
