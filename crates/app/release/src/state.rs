//! Everything release keeps: what this network published and who follows it, and what it follows,
//! where each subject takes its releases from, each arrived release and the ones its account said
//! go to, and the notes by code.
use store::{Item, Map, Set};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::{Answered, Arrival, BlobId, Follow, LinkId, Note, Published};

pub const NEXT_IN: Map<String, u64> = Map::new("next/");
pub const PUBLISHED: Map<(String, u64), Published> = Map::new("published/");
pub const NEWEST: Map<(String, String), u64> = Map::new("newest/");
pub const SUBSCRIBERS: Set<(String, LinkId)> = Set::new("subscribers/");
pub const ANSWERS: Map<(String, LinkId, String), Answered> = Map::new("answers/");
pub const SENT_TO: Map<(String, u64), Option<LinkId>> = Map::new("sent/");
pub const CAUGHT_UP_TO: Map<(String, LinkId), Option<String>> = Map::new("caught/");

pub const FOLLOWS: Map<(LinkId, String), Follow> = Map::new("follows/");
pub const SOURCES: Map<String, (LinkId, String)> = Map::new("sources/");
pub const NEXT_ARRIVAL: Item<u64> = Item::new("next_arrival");
pub const ARRIVALS: Map<u64, Arrival> = Map::new("arrivals/");
pub const LATEST: Map<String, u64> = Map::new("latest/");
pub const TOLD_GO: Set<u64> = Set::new("told_go/");

pub const NOTES: Map<Vec<u8>, Note> = Map::new("notes/");
pub const PENDING: Map<u64, Pending> = Map::new("pending/");

/// What a message release sent with a wanted reply was for.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Pending {
    /// crosspond's Request for one blob of an arrived release.
    Request { arrival: u64, blob: BlobId },
    /// programs' scheduling of an arrived release's Set.
    Set { arrival: u64 },
}
