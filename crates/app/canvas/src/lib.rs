//! canvas: drawings of screens in files, changed by saying what to do. Its query works a canvas's new
//! file out in Grida's editor, outside a block, and its op keeps what the query answered in files.
mod board;
pub mod compare;
mod discussed;
mod edges;
mod lines;
mod parts;
mod program;
mod seen;
mod state;
mod steps;
#[cfg(test)]
mod tests;
mod told;
mod work;

pub use canvas_contract::*;
pub use program::Canvas;
