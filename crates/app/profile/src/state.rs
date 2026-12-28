//! What profile keeps: each entry by its name, the owners group the vote named here before ownership
//! kept it, how many times the logo changed, the logo each linked network told, the one of this
//! network's each of them was told, and the network's own words for what its screens say.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use ownership_contract::GroupId;
use store::{Item, Kind, Map, Owned};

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

/// By language, crate, sentence and the English it was put for: what is said in its place.
pub const WORDINGS: Map<(String, String, String, String), String> = Map::new("wording/");
/// By crate and language: the revision its lines were last changed at, while it has any.
pub const WORDED: Map<(String, String), u64> = Map::new("worded/");
pub const SAY: Item<Owned<Say>> = Item::new(crate::SAY_KEY);

/// The one row whose policy says who puts the network's words, and how many times they changed.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Say {
    pub revision: u64,
}

impl Kind for Say {
    const KIND: &'static str = "profile.say";
}

pub(crate) const TABLES: &[::program::schema::Table] = &[
    ENTRIES.table(),
    OWNERS.table(),
    LOGO_REVISION.table(),
    LINKED.table(),
    TOLD.table(),
    WORDINGS.table(),
    WORDED.table(),
    SAY.table(),
];
