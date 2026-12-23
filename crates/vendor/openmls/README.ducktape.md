# openmls for JS-free wasm32 views

Taken whole from crates.io, openmls 0.9.2 (`cargo vendor`), with the delta below. chat-view,
chat's and mls-check's tests take it by path; no `[patch.crates-io]` names it.

Source: https://static.crates.io/crates/openmls/openmls-0.9.2.crate
Archive SHA-256: `ce4173f914cbc2dd28d9499f19e92f3e1bfebd9eea1607889924a77ca63d3ffc`.
Published sources retained. The published crate has no `test_vectors/`, and no license file either, so
`LICENSE` is upstream's, from the commit `.cargo_vcs_info.json` names.

The published crate refuses wasm32-unknown-unknown without its `js` feature (wasm-bindgen and
`web_time`), and a view host speaks view-wire, not JavaScript. The delta lets it build there and
reads the current time from the embedding:

- `src/lib.rs`: the wasm32 `compile_error!` is gone; `pub mod clock` is added.
- `src/lib.rs` also names the crate to its own tests (`extern crate self as openmls`), which the
  published manifest leaves unnamed.
- `src/clock.rs` (new): `clock::set_now(SystemTime)` sets the time openmls reads; with none set it
  reads `SystemTime::now()`, as before. A view sets chain time before each MLS step.
- `src/group/mls_group/config.rs`, `src/group/mls_group/past_secrets.rs`,
  `src/key_packages/lifetime.rs`, `src/schedule/message_secrets.rs` and the tests
  `src/group/mls_group/tests_and_kats/tests/past_secrets.rs` and
  `.../past_secrets_storage_compatibility.rs`: `use web_time::…` reads `use std::time::…`, and
  every `SystemTime::now()` reads `crate::clock::now()`.

`Cargo.toml` is as published: `js` still names `web-time`, and nothing here turns `js` on.

`tools/vendor-openmls.sh write` makes this folder from the published crate and this delta, keeping
this file and `LICENSE`, and
`tools/vendor-openmls.sh check`, which `tests.toml` runs on each push to main, holds the folder to
that and runs openmls's own tests over it. On a bump, edit the version and the package's sha256 in
that script, run `write`, and run mls-check's and chat's tests and a chat-view wasm build.
