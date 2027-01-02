//! The `acp` program's wasm: its exports over the `acp` crate and its node code (`acp-halo`).
program::export_awaiting!(acp::Acp);
program::export_halo!(acp_halo::AcpHalo);
