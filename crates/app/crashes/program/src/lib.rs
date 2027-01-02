//! The `crashes` program's wasm: its exports over the `crashes` crate and its node code (`crashes-halo`).
program::export_awaiting!(crashes::Crashes);
program::export_halo!(crashes_halo::Door);
