//! Everything release keeps: what this network published and who follows it, and what it follows,
//! where each subject takes its releases from, each arrived release and the ones its account said
//! go to, and the notes by code.
pub(crate) use release_contract::{
    ANSWERS, ARRIVALS, FOLLOWS, LATEST, NOTES, PUBLISHED, SOURCES, SUBSCRIBERS,
};
use store::{Item, Map, Set};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::{BlobId, LinkId};

pub const NEXT_IN: Map<String, u64> = Map::new("next/");
pub const NEWEST: Map<(String, String), u64> = Map::new("newest/");
pub const SENT_TO: Map<(String, u64), Option<LinkId>> = Map::new("sent/");
pub const CAUGHT_UP_TO: Map<(String, LinkId), Option<String>> = Map::new("caught/");
pub const NEXT_ARRIVAL: Item<u64> = Item::new("next_arrival");
pub const TOLD_GO: Set<u64> = Set::new("told_go/");
pub const PENDING: Map<u64, Pending> = Map::new("pending/");

/// What a message release sent with a wanted reply was for.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Pending {
    /// crosspond's Request for one blob of an arrived release.
    Request { arrival: u64, blob: BlobId },
    /// programs' scheduling of an arrived release's Set.
    Set { arrival: u64 },
}
