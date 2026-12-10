//! The `egress` program's wasm: its exports over the `egress` crate and its node code (`halo-extension-egress-halo`).
program::export_awaiting!(egress::Egress);
program::export_halo!(halo_extension_egress_halo::EgressHalo);
