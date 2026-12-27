//! mash: a photograph set in small print. Its query draws the picture, outside a block, and its op
//! keeps what the query answered in files.
mod kinds;
mod picture;
mod print;
mod program;
#[cfg(test)]
mod tests;

pub use mash_contract::*;
pub use program::Mash;
