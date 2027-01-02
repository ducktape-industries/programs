//! The `egress` program's wasm: its exports over the `egress` crate and its node code (`egress-halo`).
program::export_awaiting!(egress::Egress);
program::export_halo!(egress_halo::EgressHalo);
