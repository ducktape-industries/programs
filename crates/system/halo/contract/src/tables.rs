//! The halo role's rows that node code follows and reads as they are stored (docs/roles.md, "Rows
//! read as they are stored"): whatever fills the role keeps them at these keys in these shapes.
//! Every other row of halo's is its own to move.
use abi::BlobId;
use abi::open::Open;
use abi::role::halo::{Approved, Share};
use store::{Item, Map, Set, Shrunk};

use crate::{Capability, Coordinators, Grants, Node, PlacementId, Terms};

pub const NODES: Map<Vec<u8>, Shrunk<Node>> = Map::new(abi::role::halo::NODES);
pub const PLACED_FOR: Map<(String, Vec<u8>), PlacementId> = Map::new("g/");
/// The tag of the op each program hears by when a node takes less of its work, as its Hears named it.
pub const HEARS: Map<String, u8> = Map::new("e/");
pub const COORDINATORS: Item<Coordinators> = Item::new("coordinators");
/// The coordinators that keep the network's name, the digest of its first block and the keys of the
/// computers that run it, for whoever has its link, by key. No row says none.
pub const OPENS_BY_LINK: Item<Vec<Vec<u8>>> = Item::new(abi::role::halo::OPENS_BY_LINK);
pub const GRANTS: Map<String, Grants> = Map::new(abi::role::halo::GRANTS);
pub const ACCEPTS: Map<Vec<u8>, Vec<Capability>> = Map::new("m/");
pub const OWNER_GRANTS: Map<Vec<u8>, Vec<Capability>> = Map::new(abi::role::halo::OWNER_GRANTS);
/// What each computer's owner lets each program do there: a program with no row may do nothing there.
pub const MAY: Map<(String, Vec<u8>), Vec<Capability>> = Map::new("may/");
/// What a person approved each program to start on each computer, by the command's name. The computer reads
/// it at each start and takes nothing of it from the program.
pub const APPROVED: Map<(Vec<u8>, String, String), Approved> = Map::new(abi::role::halo::APPROVED);
/// How much of each computer its owner lets the network use, which its halo holds what it starts to. No row
/// is no limit.
pub const SHARES: Map<Vec<u8>, Open<Share>> = Map::new(abi::role::halo::SHARES);
pub const UNRUNNABLE: Map<(Vec<u8>, PlacementId), (BlobId, String)> = Map::new("unrunnable/");
pub const TERMS: Map<PlacementId, Shrunk<Terms>> = Map::new("t/");
/// The height each node was last asked to start again at, which its halo follows.
pub const STARTS_AGAIN: Map<Vec<u8>, u64> = Map::new(abi::role::halo::STARTS_AGAIN);
pub const OPEN_SLOTS: Set<(String, PlacementId)> = Set::new("open-slots/");
