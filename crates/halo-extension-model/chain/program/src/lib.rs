//! The `model` program's wasm: its exports over the `model` crate and its node code (`halo-extension-model-halo`).
program::export_awaiting!(model::Model);
program::export_halo!(halo_extension_model_halo::ModelHalo);
