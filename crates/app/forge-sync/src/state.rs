//! Everything forge-sync keeps: each mirror, the page of proven refs its sync has yet to handle, the
//! push of the page in flight and the pack it waits on; and each link's live pack of a repository.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Item, Map, Set};

use crate::{BlobId, LinkId, Mirror, Pack};

pub const MIRRORS: Map<String, Mirror> = Map::new("mirrors/");
pub const PROVEN: Map<(String, String), String> = Map::new("proven/");
pub const COMMANDS: Map<String, Vec<u8>> = Map::new("commands/");
pub const NEXT_ASK: Item<u64> = Item::new("next_ask");
pub const WAITING: Map<(LinkId, u64), String> = Map::new("waiting/");
pub const PENDING: Map<u64, Pending> = Map::new("pending/");

pub const NEXT_PACK: Item<u64> = Item::new("next_pack");
pub const PACKS: Map<u64, Pack> = Map::new("packs/");
pub const OPEN: Set<u64> = Set::new("open/");
pub const LIVE: Map<(LinkId, String), u64> = Map::new("live/");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Pending {
    Request { local: String, blob: BlobId },
    Push { local: String },
}
