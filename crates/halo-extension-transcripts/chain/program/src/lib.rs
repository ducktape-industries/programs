//! The `transcripts` program's wasm: its exports over the `transcripts` crate and its node code (`halo-extension-transcripts-halo`).
program::export_awaiting!(transcripts::Transcripts);
program::export_halo!(halo_extension_transcripts_halo::TranscriptsHalo);
