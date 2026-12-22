//! Paths as files spells them (NFC, absolute, `/`-separated), and the namespace roots a network
//! names in files' params: each a top folder and the folders `depth` levels beneath it, which the
//! chain alone writes, owned by the account each is named after or by one program, by its id now.

#[cfg(test)]
mod tests;
pub use files_contract::paths::*;
