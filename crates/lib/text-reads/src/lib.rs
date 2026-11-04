//! Text as agent tools read it from any program: line ranges, markdown sections and outlines, Rust
//! items, and literal search with its hits as a tool shows them.
pub mod grep;
pub mod lines;
pub mod sought;
pub mod symbols;

pub const WHOLE_UP_TO: u64 = 4096;
pub mod edits;
