//! The `storage-folder` program's wasm: its exports over the `storage-folder` crate and its node code (`halo-extension-storage-folder-halo`).
program::export!(storage_folder::StorageFolder);
program::export_halo!(storage_kind::placed::Keeper<halo_extension_storage_folder_halo::Folder>);
