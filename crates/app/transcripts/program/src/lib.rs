//! The `transcripts` program's wasm: its exports over the `transcripts` crate and its node code (`transcripts-halo`).
program::export_awaiting!(transcripts::Transcripts);
program::export_halo!(transcripts_halo::TranscriptsHalo);
