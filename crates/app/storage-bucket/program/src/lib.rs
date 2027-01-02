//! The `storage-bucket` program's wasm: its exports over the `storage-bucket` crate and its node code (`storage-bucket-halo`).
program::export!(storage_bucket::StorageBucket);
program::export_halo!(storage_kind::placed::Keeper<storage_bucket_halo::Bucket>);
