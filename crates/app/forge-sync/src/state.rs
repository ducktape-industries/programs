//! Everything forge-sync keeps: each mirror, the page of proven refs its sync has yet to handle, the
//! push of the page in flight, how far forge took it, and the pack it waits on; each link's live pack of
//! a repository; and what each network may copy, by that network's id.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Item, Map, Set};

use crate::rules::holders::Card;
use crate::{BlobId, LinkId, Mirror, NetworkId, Pack, Shared};

pub const MIRRORS: Map<String, Mirror> = Map::new("mirror/");
pub const PROVEN: Map<(String, String), String> = Map::new("proven/");
pub const COMMANDS: Map<String, Vec<u8>> = Map::new("commands/");
pub const TAKING: Map<String, Taking> = Map::new("taking/");
pub const UNSTAGING: Set<String> = Set::new("unstaging/");
pub const NEXT_ASK: Item<u64> = Item::new("next_ask");
pub const WAITING: Map<(LinkId, u64), String> = Map::new("waiting/");
pub const PENDING: Map<u64, Pending> = Map::new("pending/");

/// Where builds that knew nothing of who may copy what read the number of the pack they made next.
pub const NUMBERED_BEFORE: Item<u64> = Item::new("next_pack");
pub const NEXT_PACK: Item<u64> = Item::new("pack-next");
pub const PACKS: Map<u64, Pack> = Map::new("pack/");
pub const OPEN: Set<u64> = Set::new("open/");
pub const LIVE: Map<(LinkId, String), u64> = Map::new("live/");
pub const OFFERED: Set<(LinkId, Vec<u8>, u64)> = Set::new("offered/");

pub const SHARES: Map<NetworkId, Shared> = Map::new("shares/");
pub const WISHES: Map<NetworkId, Wished> = Map::new("wishes/");
pub const NEXT_WISH: Item<u64> = Item::new("next-wish");

/// What came of the last repository a network asked for that it may not copy.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Wished {
    Open(OpenWish),
    Declined,
}

// The part forge takes, if one is left, and the byte its next run goes on from.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Taking {
    pub pack: Option<BlobId>,
    pub from: u64,
    pub asked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Pending {
    Request { local: String, blob: BlobId },
    Push { local: String },
    Create { local: String },
    Stage { local: String },
    Unstage { local: String },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct OpenWish {
    pub asked: u64,
    pub repo: String,
    pub since: u64,
    pub card: Option<Card>,
}
