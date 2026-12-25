//! The validators' protocol decisions, in the layout the kernel reads them from (`abi::protocol`),
//! and the rows this program keeps them in.
pub use abi::protocol::{
    Activation, Adoption, Assignment, Away, Binary, Core, Failed, Founding, History, Import, Input,
    Platform, Source, Start, Turns, Upgrade, after_opening, opening,
};
use store::{Item, Map};

pub const START: Item<Start> = Item::new(abi::protocol::START);
pub const CHANGES: Map<u64, Adoption> = Map::new(abi::protocol::CHANGES);
pub const LATEST: Item<u64> = Item::new(abi::protocol::LATEST);
pub const CORES: Map<u64, Core> = Map::new(abi::protocol::CORES);
pub const TURNS: Item<Turns> = Item::new(abi::protocol::TURNS);
