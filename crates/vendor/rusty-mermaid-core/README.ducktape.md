# rusty-mermaid-core for fence-view's mermaid blocks

Taken whole from crates.io, rusty-mermaid-core 0.2.0 (MIT), with the delta below. The workspace's
`[patch.crates-io]` names this path, so rusty-mermaid-diagrams' dependency on it resolves here.

Source: https://static.crates.io/crates/rusty-mermaid-core/rusty-mermaid-core-0.2.0.crate
Archive SHA-256: `f5f52a4bbcf5e0a71cb3196ba21d3aeafee381a49d8d861e2af56a4f54cb047d`.
Published sources retained. The published crate has no license file, so `LICENSE` is upstream's, from the
commit `.cargo_vcs_info.json` names.

The published crate measures unstripped text only through the inherent
`SimpleTextMeasure::measure_raw`, a monospace guess. fence-view measures text with the faces
the app host draws (`text.measure`), so raw measuring goes through the `TextMeasure` trait:

- `src/text.rs`: `TextMeasure` gains `fn measure_raw(&self, text, style) -> TextSize`; the
  `SimpleTextMeasure` impl answers it with the inherent `SimpleTextMeasure::measure_raw`, as before.
- `src/text.rs`, `src/lib.rs`: `strip_markup` is public and re-exported, so the view draws a label
  as the same stripped text it was measured as.

- `src/types.rs`: a hex colour that holds a letter past ASCII is no colour. The published
  `Color::from_hex` counts bytes and slices two at a time, so `fill:#가` ends in a panic.

No other file differs. On a bump, reapply the delta and check that rusty-mermaid-diagrams calls no
inherent `SimpleTextMeasure::measure_raw` outside `to_scene` defaults.
