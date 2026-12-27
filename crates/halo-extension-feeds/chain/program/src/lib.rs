//! The `feeds` program's wasm: its exports over the `feeds` crate and its node code (`halo-extension-feeds-halo`).
program::export_awaiting!(feeds::Feeds);
program::export_halo!(halo_extension_feeds_halo::FeedsHalo);
