//! The `model` program's wasm: its exports over the `model` crate and its node code (`model-halo`).
program::export_awaiting!(model::Model);
program::export_halo!(model_halo::ModelHalo);
