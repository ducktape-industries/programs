//! The `rank` program's wasm: its exports over the `rank` crate and its node code (`halo-extension-rank-halo`).
program::export_awaiting!(rank::Rank);
program::export_halo!(halo_extension_rank_halo::RankHalo);
