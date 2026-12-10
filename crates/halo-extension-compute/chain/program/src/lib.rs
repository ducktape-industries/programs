//! The `compute` program's wasm: its exports over the `compute` crate and its node code (`halo-extension-compute-halo`).
program::export_awaiting!(compute::Compute);
program::export_halo!(halo_extension_compute_halo::ComputeHalo);
