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
- `src/styles.rs`: `box_style_suffixes` keeps `0`, `px`, `auto`, `full` and the shares. Its steps in rems
  (`0p5` to `128`: `gap_2`, `px_5`, `h_10`) are gone. They are a scale of their own (3.25, 6.5, 9.75, 13 and
  16.25 px at the views' 13 px root) beside the one every view is drawn on, `design::space`, so a view that
  used both stood its rows and its page edges a pixel or two off its neighbours. A length is a step of that
  ladder, by name, or a `px` of the view's own.
  `corner_suffixes` keeps `none` and `full`: `design::radius` draws a control and a card square and only a face or
  a dot round, so `rounded_md` is no part of it, and a corner drawn on purpose says its own `rounded(px(..))`.

It moves with view-gpui: on a bump, take the macros published beside that gpui and give them this name.
