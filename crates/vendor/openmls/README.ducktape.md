# openmls for JS-free wasm32 views

Taken whole from crates.io, openmls 0.9.2 (`cargo vendor`), with the delta below. chat-view,
chat's and mls-check's tests take it by path; no `[patch.crates-io]` names it.

Source: https://static.crates.io/crates/openmls/openmls-0.9.2.crate
Archive SHA-256: `ce4173f914cbc2dd28d9499f19e92f3e1bfebd9eea1607889924a77ca63d3ffc`.
Published sources retained. The published crate has no `test_vectors/`, and no license file either, so
`LICENSE` is upstream's, from the commit `.cargo_vcs_info.json` names.

The published crate refuses wasm32-unknown-unknown without its `js` feature (wasm-bindgen and
`web_time`), and a view host speaks view-wire, not JavaScript. The delta lets it build there, where
nothing tells the time, and lets no step depend on it: a KeyPackage and a leaf stand until something
ends them, never until a date (conversations' README, KeyPackages):

- `src/lib.rs`: the wasm32 `compile_error!` is gone, and the crate is named to its own tests
  (`extern crate self as openmls`), which the published manifest leaves unnamed.
- `src/key_packages/lifetime.rs`: `Lifetime::validate` accepts every lifetime, so a peer's package
  written with a date is taken past it, and the default one a leaf is written with never ends.
- `src/group/mls_group/past_secrets.rs`: an epoch's secrets are kept with no time.
- `src/group/mls_group/config.rs`, `src/group/mls_group/past_secrets.rs`,
  `src/key_packages/lifetime.rs`, `src/schedule/message_secrets.rs` and the tests
  `src/group/mls_group/tests_and_kats/tests/past_secrets.rs` and
  `.../past_secrets_storage_compatibility.rs`: `use web_time::…` reads `use std::time::…`.

`Cargo.toml` is as published: `js` still names `web-time`, and nothing here turns `js` on.

`tools/vendor-openmls.sh write` makes this folder from the published crate and this delta, keeping
this file and `LICENSE`, and
`tools/vendor-openmls.sh check`, which `vendored.toml` runs when programs are published, holds the folder to
that and runs openmls's own tests over it, but those that assert a leaf refused past its date or
secrets deleted by their age, which this delta ends.

## On a bump

Edit the version and the package's sha256 in that script, run `write`, and run mls-member's,
mls-check's and chat's tests and a chat-view wasm build.

mls-member's tests open what earlier versions wrote, saved in `crates/lib/mls-member/src/kept`: archives,
shared secrets, account keys, whole devices, and a KeyPackage upload with the Welcome that joins by it. A
saved file is never written again. Where a stored name or an encoding changed they fail, and
`crates/lib/mls-member/src/form.rs` gains a version whose reader still opens the earlier ones, before the
bump merges.

A device that runs the version before the bump meets what the new one writes. It leaves an upload of a
later form until it is updated (`later_form`, `crates/sdk/mls-keys/README.md`), and so opens the Welcomes
to it only then. Clients from before `later_form` pass over such an upload for good, so new uploads are
written in a new form only once the apps and `ducktape-sealed` that people run know `later_form`.

### What 0.10.0 changes for us

Read from the published sources of 0.9.2 and 0.10.0 and of the storage crates each takes, not run:

- `KeyPackageInfo` (`src/components/vc_derivation_info.rs`) ends in a new field, `extensions<V>`, so neither
  version reads the other's `KeyPackageUpload`. The changelog doesn't say so. What a commit carries for the
  account's other devices, the secrets of an epoch and the state in a shared secret are the same.
- `EmulationEpochState` is `VcDerivationEpochState`, and its row has that name (`openmls_memory_storage`).
  `RegisteredVcEmulationEpoch`, one record a group, is `VcDerivationEpochLogEntry`, a row for each
  registration, and `VcEmulationBinding` is a row for each epoch of a group. Rows by the earlier names,
  which a device's state and an archive hold, aren't looked for, so they are carried over
  (`from_legacy_record`, on both).
- `register_vc_emulation_epoch` is gone. openmls registers by itself, for a group made or joined as an
  `emulation_group` and at the commits that change who is in it. A stored group counts as one only by its
  registration's row, so a device group whose row is not carried over registers nothing. A commit and a
  batch of KeyPackages name the device group in place of the epoch, and take its newest.
- A registration reads the clock (`SystemTime::now()`), which panics in a view. The delta has to end that,
  as it does for past secrets.
- `Capabilities::builder()` starts with no cipher suite and no credential type, so mls-member's
  `vc_capabilities` has to list ours and `CredentialType::Basic`.
- `mark_as_last_resort` marks a KeyPackage by a component in its `app_data_dictionary` and no longer by the
  `last_resort` extension, which is all that 0.9.2 looks for. Setting the extension as well keeps both.
- `openmls_traits`, `openmls_rust_crypto` and `openmls_basic_credential` go to 0.7.0, and the least Rust is
  1.94.
