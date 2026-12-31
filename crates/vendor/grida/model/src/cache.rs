//! Grida's caches the model reads: its hashing and its geometry, over our [`paragraph`].
#[path = "../../upstream/grida/src/cache/fast_hash.rs"]
pub mod fast_hash;
#[path = "../../upstream/grida/src/cache/geometry.rs"]
pub mod geometry;
#[path = "paragraph.rs"]
pub mod paragraph;
