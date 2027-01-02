//! The `email` program's wasm: its exports over the `email` crate and its node code (`email-halo`).
program::export_awaiting!(email::Email);
program::export_halo!(email_halo::Door);
