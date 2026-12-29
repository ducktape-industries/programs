//! The `identity` program's wasm: its exports over the `identity` crate, and in a custom section the
//! faces it brings a network to lend, which `stand_ins.rs` there reads.
program::export_awaiting!(identity::Identity);

macro_rules! faces {
    () => {
        include_bytes!(concat!(env!("OUT_DIR"), "/faces"))
    };
}

/// Only the section holds them: a `#[used]` static would keep a second copy in the program's memory.
const _: () = {
    #[cfg_attr(target_arch = "wasm32", unsafe(link_section = "ducktape.faces"))]
    static _FACES: [u8; faces!().len()] = *faces!();
};
