//! What profile keeps: each entry by its name, the owners group the vote named here before ownership
//! kept it, how many times the logo changed, the logo each linked network told, and the one of this
//! network's each of them was told.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use ownership_contract::GroupId;
use store::{Item, Map};

use crate::{BlobId, Entry, LinkId, LinkedLogo};

pub const ENTRIES: Map<String, Entry> = Map::new("e/");

pub const OWNERS: Item<GroupId> = Item::new("owners");
pub const LOGO_REVISION: Item<u64> = Item::new("logo_revision");
pub const LINKED: Map<LinkId, LinkedLogo> = Map::new("linked/");
pub const TOLD: Map<LinkId, Told> = Map::new("told/");

/// This network's logo as a linked network was told it: its revision, the blob offered there for
/// it, and whether the other end took it for certain rather than being on its way.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Told {
    pub revision: u64,
    pub offered: Option<BlobId>,
    pub taken: bool,
}

pub(crate) const TABLES: &[::program::schema::Table] = &[
    ENTRIES.table(),
    OWNERS.table(),
    LOGO_REVISION.table(),
    LINKED.table(),
    TOLD.table(),
];
