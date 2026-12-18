//! The `connect` program's wasm: its exports over the `connect` crate and its node code (`halo-extension-connect-halo`).
program::export_awaiting!(connect::Connect);
program::export_halo!(halo_extension_connect_halo::Door);
