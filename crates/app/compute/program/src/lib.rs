//! The `compute` program's wasm: its exports over the `compute` crate and its node code (`compute-halo`).
program::export_awaiting!(compute::Compute);
program::export_halo!(compute_halo::ComputeHalo);
