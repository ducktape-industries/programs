# view-abi: a view's wasm module, as its host runs it

A view is a plain core wasm module, bytes through its own memory:

```text
import ducktape_view.panicked(ptr: u32, len: u32)
export alloc(len: u32) -> u32
export init()
export tick(ptr: u32, len: u32) -> u64
export snapshot() -> u64
export restore(ptr: u32, len: u32) -> u64
```

The host writes an argument into a buffer `alloc` handed it, and the view owns that buffer from the
call on. A `u64` answer is `pack`ed: it names bytes the view keeps until the next export is entered,
so the host copies them out before it calls again. `tick` answers an encoded `Frame`; `snapshot` and
`restore` answer an `encode_result`. A module may carry its program's notifier beside the view, by
two more exports that share `alloc` and the memory (`view-wire/src/notifier.rs`).

## Which wasm a view may hold

WebAssembly 1.0 and the features `WASM_FEATURES` names, which are what `cargo build --target
wasm32-unknown-unknown` emits by default. No SIMD, tail calls, exceptions, threads, GC, several
memories or 64-bit memory.

The app also refuses these shapes, because it rewrites each module to carry its own fuel and memory
bounds and they would run or trap outside them:

- a start function;
- an imported memory or table;
- a table or a global of `externref`;
- an export named `gas_left`.

`tools/check-view-abi.py` refuses the same when a view is built, and the app's `view-meter` when it
is loaded: both read `WASM_FEATURES`. A name is added here once every engine that runs views has it,
and an app that knows it is out, since an app built before refuses the module whole.
