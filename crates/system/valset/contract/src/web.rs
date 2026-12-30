//! The web app a network serves: the archive the validators' vote put up and the one before it, both
//! held here, so a vote can go back with no bytes to send. Every node serves the archive under /app.
pub use validators_role::web::{KIND, WEB, Web, held_archive};

pub const FILE: &str = "web.tar.zst";
