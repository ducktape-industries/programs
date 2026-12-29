//! The `acp` program's wasm: its exports over the `acp` crate and its node code (`halo-extension-acp-halo`).
program::export_awaiting!(acp::Acp);
program::export_halo!(halo_extension_acp_halo::AcpHalo);
