//! Everything forge-sync keeps: each mirror, the page of proven refs its sync has yet to handle, the
//! push of the page in flight, how far forge took it, and the pack it waits on; which mirrors are copies of
//! the newest state; each link's live pack of a repository; and what each network may copy, by that
//! network's id, and what all of them may.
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

pub const COPIES: Map<(NetworkId, String), Copy> = Map::new("copies/");
/// The commits the pack in flight brings without a parent of theirs.
pub const CUT: Map<String, Vec<String>> = Map::new("cut/");

/// Where builds that knew nothing of who may copy what read the number of the pack they made next.
pub const NUMBERED_BEFORE: Item<u64> = Item::new("next_pack");
pub const NEXT_PACK: Item<u64> = Item::new("pack-next");
pub const PACKS: Map<u64, Pack> = Map::new("pack/");
pub const OPEN: Set<u64> = Set::new("open/");
pub const LIVE: Map<(LinkId, String), u64> = Map::new("live/");
pub const OFFERED: Set<(LinkId, Vec<u8>, u64)> = Set::new("offered/");

/// What each pack is of that was asked as a branch stands, without the history from before its copy began.
pub const NEWEST: Map<u64, Newest> = Map::new("newest/");
/// A commit of a repository that a network has from here, which its next pack of a branch goes on from: no
/// older one is sent to it. It stays as the role shuts to that network, which keeps what it copied.
pub const GIVEN: Map<(NetworkId, String), String> = Map::new("given/");

pub const SHARES: Map<NetworkId, Shared> = Map::new("shares/");
/// The one branch of a repository that every network may copy, as a ref's name.
pub const PUBLISHED: Map<String, String> = Map::new("published/");
pub const WISHES: Map<NetworkId, Wished> = Map::new("wishes/");
pub const NEXT_WISH: Item<u64> = Item::new("next-wish");

/// What came of the last repository a network asked for that it may not copy.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Wished {
    Open(OpenWish),
    Declined,
}

/// A copy of the newest state of a network's repository, held by mirror `local`, which there is none of
/// until a link to that network is open.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Copy {
    pub local: String,
    pub waits: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Newest {
    /// The branch, as a ref's name.
    pub branch: String,
    /// What its network was given before, by `GIVEN` as it asked.
    pub given: Option<String>,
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
