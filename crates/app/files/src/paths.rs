//! Paths as files spells them (NFC, absolute, `/`-separated), and the namespace roots a network
//! names in files' params: each a top folder and the folders `depth` levels beneath it, which the
//! chain alone writes: one folder per account (`homes.rs`), or one program's, by its id now.

#[cfg(test)]
mod tests;
pub use files_contract::paths::*;
