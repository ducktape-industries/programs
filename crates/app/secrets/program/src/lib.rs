//! The `secrets` program's wasm: its exports over the `secrets` crate and its node code (`halo-extension-secrets-halo`).
program::export!(secrets::Secrets);
program::export_halo!(halo_extension_secrets_halo::Mover);
