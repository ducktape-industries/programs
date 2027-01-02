//! The `crosspond` program's wasm: its exports over the `crosspond` crate and its node code (`crosspond-halo`).
program::export_awaiting!(crosspond::Crosspond);
program::export_halo!(crosspond_halo::CrosspondHalo);
