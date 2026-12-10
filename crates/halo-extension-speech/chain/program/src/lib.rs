//! The `speech` program's wasm: its exports over the `speech` crate and its node code (`halo-extension-speech-halo`).
program::export_awaiting!(speech::Speech);
program::export_halo!(halo_extension_speech_halo::SpeechHalo);
