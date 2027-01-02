//! The `forge-sync` program's wasm: its exports over the `forge-sync` crate and its node code (`forge-sync-halo`).
program::export_awaiting!(forge_sync::ForgeSync);
program::export_halo!(forge_sync_halo::ForgeSyncHalo);
