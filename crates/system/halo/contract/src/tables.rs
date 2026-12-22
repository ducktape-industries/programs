//! The tables of halo's a reader of placements follows: the nodes, each program's placement on a
//! node, and each placement's terms.
use store::Map;

use crate::{Node, PlacementId, Terms};

pub const NODES: Map<Vec<u8>, Node> = Map::new("n/");
pub const PLACED_FOR: Map<(String, Vec<u8>), PlacementId> = Map::new("g/");
/// The tag of the op each program hears its lost nodes by, as its own Hears named it.
pub const HEARS: Map<String, u8> = Map::new("e/");
pub const TERMS: Map<PlacementId, Terms> = Map::new("t/");
