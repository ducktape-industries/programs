//! The founding a pack ships as founding.wasm: one procedure over a port, which a node drives one
//! answer at a time through the founding_next export.

#[macro_use(as_is, say)]
extern crate design as _;

mod drive;
mod port;
mod procedure;
mod wasm;

pub use drive::{Driven, Running, Stop};
pub use port::{Port, Refused};
pub use procedure::found;

design::sentences!();
