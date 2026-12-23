//! The halo role's rows that node code follows and reads as they are stored (docs/roles.md, "Rows
//! read as they are stored"): whatever fills the role keeps them at these keys in these shapes.
//! Every other row of halo's is its own to move.
use store::{Map, Shrunk};

use crate::{Node, PlacementId, Terms};

pub const NODES: Map<Vec<u8>, Shrunk<Node>> = Map::new(abi::role::halo::NODES);
pub const PLACED_FOR: Map<(String, Vec<u8>), PlacementId> = Map::new("g/");
/// The tag of the op each program hears by when a node takes less of its work, as its Hears named it.
pub const HEARS: Map<String, u8> = Map::new("e/");
pub const TERMS: Map<PlacementId, Shrunk<Terms>> = Map::new("t/");
