//! The `connect` program's wasm: its exports over the `connect` crate and its node code (`connect-halo`).
program::export_awaiting!(connect::Connect);
program::export_halo!(connect_halo::Door);
