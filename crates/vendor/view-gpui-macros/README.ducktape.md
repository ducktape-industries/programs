# gpui-pre-macros for view-gpui

The macros that write the methods of `Styled` in `crates/vendor/view-gpui`. Taken whole from crates.io,
gpui-pre-macros 0.3.10 (Apache-2.0, `LICENSE-APACHE` as published), with the delta below.

Source: https://static.crates.io/crates/gpui-pre-macros/gpui-pre-macros-0.3.10.crate
Archive SHA-256: `9c95d70a9fe10701533606c6135f9a1d4cd96e87e4e6062b3d426eb57b415daf`.

- `Cargo.toml`: the package is named `view-gpui-macros`; the lib keeps its name, `gpui_macros`. Cargo keeps
  one 0.3 of a crate in a build, and the kit the app links beside view-gpui asks for `gpui-pre-macros` at a
  version of its own. Under one name each side would hold the other to its version, and a view built with a
  lock of its own would take the newest one, whose 0.3.15 and later call `str::trim_prefix`, which
  `rust-toolchain.toml`'s Rust does not have.

It moves with view-gpui: on a bump, take the macros published beside that gpui and give them this name.
