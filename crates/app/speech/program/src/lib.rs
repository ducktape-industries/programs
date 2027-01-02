//! The `speech` program's wasm: its exports over the `speech` crate and its node code (`speech-halo`).
program::export_awaiting!(speech::Speech);
program::export_halo!(speech_halo::SpeechHalo);
