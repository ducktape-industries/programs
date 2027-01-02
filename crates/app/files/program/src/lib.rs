//! The `files` program's wasm: its exports over the `files` crate and its node code (`files-halo`).
program::export!(files::Files);
program::export_halo!(files_halo::FilesHalo);
