//! The `forge` program's wasm: its exports over the `forge` crate, the program and the node code
//! a node forge is placed on runs.
program::export_awaiting!(forge::Forge);
program::export_halo!(forge::ForgeHalo);
