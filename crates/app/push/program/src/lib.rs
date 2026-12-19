//! The `push` program's wasm: its exports over the `push` crate, the program and the node code the
//! node holding the route's sending key runs.
program::export_awaiting!(push::Push);
program::export_halo!(push::PushHalo);
