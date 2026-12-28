//! The `languages` program's wasm: its exports over the `languages` crate, and in its custom sections the languages it
//! brings an app, `assets/languages.json` and each module beside it.
program::export!(languages::Languages);

/// Only the section holds the file: a `#[used]` static would keep a second copy of it in the program's memory.
macro_rules! section {
    ($name:literal, $file:literal) => {
        const _: () = {
            #[cfg_attr(target_arch = "wasm32", unsafe(link_section = $name))]
            static _SECTION: [u8; include_bytes!($file).len()] = *include_bytes!($file);
        };
    };
}

section!("ducktape.languages", "../../assets/languages.json");
section!("ducktape.language.wgsl", "../../assets/wgsl.wasm");
