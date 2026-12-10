//! The `files` program's wasm: its exports over the `files` crate and its node code (`halo-extension-files-halo`).
program::export!(files::Files);
program::export_halo!(halo_extension_files_halo::FilesHalo);
