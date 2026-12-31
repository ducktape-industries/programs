//! The `crashes` program's wasm: its exports over the `crashes` crate and its node code (`halo-extension-crashes-halo`).
program::export_awaiting!(crashes::Crashes);
program::export_halo!(halo_extension_crashes_halo::Door);
