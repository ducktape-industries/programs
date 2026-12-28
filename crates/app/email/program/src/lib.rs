//! The `email` program's wasm: its exports over the `email` crate and its node code (`halo-extension-email-halo`).
program::export_awaiting!(email::Email);
program::export_halo!(halo_extension_email_halo::Door);
