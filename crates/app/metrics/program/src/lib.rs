//! The `metrics` program's wasm: its exports over the `metrics` crate, the program and the code the
//! computers it is placed on run.
program::export_awaiting!(metrics::Metrics);
program::export_halo!(metrics::MetricsHalo);
