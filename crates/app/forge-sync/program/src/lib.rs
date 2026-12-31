//! The `forge-sync` program's wasm: its exports over the `forge-sync` crate and its node code (`halo-extension-forge-sync-halo`).
program::export_awaiting!(forge_sync::ForgeSync);
program::export_halo!(halo_extension_forge_sync_halo::ForgeSyncHalo);
