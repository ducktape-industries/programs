//! The `crosspond` program's wasm: its exports over the `crosspond` crate and its node code (`halo-extension-crosspond-halo`).
program::export_awaiting!(crosspond::Crosspond);
program::export_halo!(halo_extension_crosspond_halo::CrosspondHalo);
