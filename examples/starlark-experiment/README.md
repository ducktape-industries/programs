# Starlark on the existing program runtime

An isolated experiment, not a deployed interpreter or a production scripting API. The guest accepts a Borsh String: Starlark source, or a `DIRECT:*` input for the same-work Rust control. The `direct` feature removes the interpreter and continuation bridge. No node or runtime ABI changes are required.

`write(path, text)` stores a UTF-8 chunk and calls the real files Commit as the invoking account; `read(path, offset, len)` reads the real files program. `sha256(text)` uses the SDK hash host function. `call(target, text)` passes UTF-8 bytes to an existing program and expects UTF-8 output; it is not a schema encoder. Errors reject the whole execution. External deferred effects are not exercised.

## Inputs and build

Keep a core checkout beside the programs checkout, named `core`. The host runner uses core commit `49929281aadf0ac4266968fc81a1c42cb2254255`. Build with Rust 1.96.1 and Binaryen 132; the interpreter dependency is locked to Starlark 0.14.2. The SDK's own core pin remains unchanged.

From `guest/`, build with `--locked --release --target wasm32-unknown-unknown` and `CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS='--cfg getrandom_backend="unsupported" -C link-arg=--export=__stack_pointer'`. The unsupported backend rejects transitive randomness rather than adding a random host import. Compile `guest-stack.wat` with wasm-tools, merge it with the guest using wasm-merge module names `guest` and `gueststack`, then run wasm-opt `--asyncify --pass-arg=asyncify-ignore-imports`. For the direct control build with `--features direct`, omit the stack export flag, merging and Asyncify.

Build real files and programs Wasm separately from the programs root: `cargo build --locked --release --target wasm32-unknown-unknown -p files --features program`, then the same command with `-p programs`. Set `FILES_WASM` and `PROGRAMS_WASM` to those artifacts. Build `host/` with `cargo build --locked --release`. Run its binary with the guest artifact followed by case paths. Run file controls and interpreted workloads in separate fresh hosts for identical initial state.

## Cases and boundary

`files-hundred.star` and `files-direct.star` each perform 100 creates and 100 modifications. The runner reads back all final contents. `files-success.star`, `files-fail.star` and `files-fuel-fail.star` exercise dependent read/write and error/fuel rollback. Run access guard, delegate, deny after success to test a different invoking account; these are kernel test fixtures, not production identity/ownership coverage. Empty and compute cases assert output and unchanged files Head. Rollback cases require their intended refusal and ordered successful files Commit child receipts before checking final state. Run `SCRIPT_WASM=<interpreted artifact> cargo test --locked --release --manifest-path host/Cargo.toml --test rollback` with the same files/programs environment to verify that early explicit failure, non-fuel failure and authority denial without a preceding write are rejected by the oracle.

The test founding uses existing kernel fixture roles, real files/programs, fuel 1,000,000,000 and no memory limit. Those are experiment parameters, not proposed production limits. The guest-only continuation bridge uses unsafe Wasm stack control and auxiliary stacks sized from current linear memory. This is feasibility code, not a proven resource policy. Same-execution rollback is exercised; later external resumes, cross-architecture determinism, production authorization wiring and live TPS are not established.
