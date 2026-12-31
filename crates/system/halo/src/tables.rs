//! The rows more than one of halo's modules reads. A computer's halo reads some of them as they are stored,
//! at the keys `abi::role::halo` names (docs/roles.md, "Rows read as they are stored"): whatever fills the
//! role keeps those in these shapes. Every other row is halo's own to move.
use abi::BlobId;
use abi::given::GivenTo;
use abi::open::Open;
use abi::role::halo::{Approved, ApprovedPlace, Share};
use store::{Item, Map, Set, Shrunk};

use crate::{Capability, Coordinators, Grants, Node, PlacementId, Terms};

pub(crate) const NODES: Map<Vec<u8>, Shrunk<Node>> = Map::new(abi::role::halo::NODES);
pub(crate) const PLACED_FOR: Map<(String, Vec<u8>), PlacementId> = Map::new("g/");
/// The tag of the op each program hears by when a node takes less of its work, as its Hears named it.
pub(crate) const HEARS: Map<String, u8> = Map::new("e/");
pub(crate) const COORDINATORS: Item<Coordinators> = Item::new("coordinators");
/// The coordinators that keep the network's name, the digest of its first block and the keys of the
/// computers that run it, for whoever has its link, by key. No row says none.
pub(crate) const OPENS_BY_LINK: Item<Vec<Vec<u8>>> = Item::new(abi::role::halo::OPENS_BY_LINK);
pub(crate) const GRANTS: Map<String, Grants> = Map::new(abi::role::halo::GRANTS);
pub(crate) const ACCEPTS: Map<Vec<u8>, Vec<Capability>> = Map::new("m/");
pub(crate) const OWNER_GRANTS: Map<Vec<u8>, Vec<Capability>> =
    Map::new(abi::role::halo::OWNER_GRANTS);
/// What a computer's owner gave each program placed there. A computer opens nothing to it that isn't here.
pub(crate) const GIVEN: Map<(Vec<u8>, String), Open<GivenTo>> = Map::new(abi::role::halo::GIVEN);
/// The code of this program that wrote a row there for each slot. While another runs, a computer reads
/// `OWNER_GRANTS`.
pub(crate) const GIVEN_BY_NAME: Item<BlobId> = Item::new(abi::role::halo::GIVEN_BY_NAME);
/// Written once and for good, as each program that is to read what the others did on a computer has
/// `Capability::Counts` by name. From then on a computer tells it to no other.
pub(crate) const COUNTS_BY_NAME: Item<bool> = Item::new(abi::role::halo::COUNTS_BY_NAME);
/// The powers of each such row by name, as halo kept them before there were any (`may`).
pub(crate) const MAY: Map<(String, Vec<u8>), Vec<Capability>> = Map::new("may/");
/// What a person approved each program to start on each computer, by the command's name. The computer reads
/// it at each start and takes nothing of it from the program.
pub(crate) const APPROVED: Map<(Vec<u8>, String, String), Approved> =
    Map::new(abi::role::halo::APPROVED);
/// The one place on its own network a computer lets such a command reach, under the same key. The computer
/// reads it with the row above. No row is none.
pub(crate) const APPROVED_PLACES: Map<(Vec<u8>, String, String), Open<ApprovedPlace>> =
    Map::new(abi::role::halo::APPROVED_PLACES);
/// How much of each computer its owner lets the network use, which its halo holds what it starts to. No row
/// is no limit.
pub(crate) const SHARES: Map<Vec<u8>, Open<Share>> = Map::new(abi::role::halo::SHARES);
pub(crate) const UNRUNNABLE: Map<(Vec<u8>, PlacementId), (BlobId, String)> =
    Map::new("unrunnable/");
pub(crate) const TERMS: Map<PlacementId, Shrunk<Terms>> = Map::new("t/");
/// The height each node was last asked to start again at, which its halo follows.
pub(crate) const STARTS_AGAIN: Map<Vec<u8>, u64> = Map::new(abi::role::halo::STARTS_AGAIN);
pub(crate) const OPEN_SLOTS: Set<(String, PlacementId)> = Set::new("open-slots/");
