# gpui's data types for the view SDK

The view SDK (view-wire, view, json-render) describes a view's tree in gpui's own
types: geometry, colour, style, text style, input events, keystrokes, element and
entity ids, image sources and the list enums. It needs those types, not gpui's
runtime. This crate holds them, taken from the published gpui-pre, under the lib
name `gpui`, so the SDK's `use gpui::...` reads as before. The workspace's `gpui`
dependency names it, so no view links gpui's runtime. The app draws with a
copy of gpui it keeps and changes itself (`vendor/gpui` in the app repository).

Source: https://static.crates.io/crates/gpui-pre/gpui-pre-0.3.10.crate
Archive SHA-256: `df4b5f8d0c278308df2f11e0bfe0212dd77d7848ce1bdc4b9d513334414396f6`.
Apache-2.0, as published (`LICENSE-APACHE`). Its own dependencies come from crates.io,
gpui-pre-collections and -refineable at `=0.3.10`, but for two:
- `gpui_shared_string` is zed's own crate, the one the app's gpui names: the app hands a view's
  `SharedString`s to its gpui as they are, so both sides name one type and this one follows the app.
  0.3.0 differs from gpui-pre-shared-string 0.3.10 in that `==` looks at the pointer and length before
  the bytes; what it answers, the hash and the serde shape are the same.
- `gpui_macros` is `../view-gpui-macros`, the published macros under a name of this repository's own.
  They only write code, so nothing of them crosses to the app, and the app's kit takes the published
  crate at whatever version it needs.

Taken whole: `geometry.rs`, `color.rs`, `style.rs`, `styled.rs`, `interactive.rs`,
`platform/keystroke.rs`, `platform/keyboard.rs`, `text_system/font_features.rs`,
`text_system/font_fallbacks.rs`. What is cut from them is runtime only: items that
take a `Window`, `App` or `Context`, painting, layout (taffy), the `InputEvent`
dispatch impls, and their imports. Nothing a value carries is cut.

Gathered into new files, each item copied as published:
- `items.rs`: `Font`, `FontWeight`, `FontStyle`, `TextRun` (text_system.rs),
  `CursorStyle`, `TextInputConfiguration` and its enums (platform.rs),
  `OperatingSystem` (platform_info.rs), `BorderStyle` (scene.rs).
- `ids.rs`: `EntityId` (entity_map.rs), `FocusId` and `ElementId` (window.rs).
- `images.rs`: `RenderImage`, `ImageId` (assets.rs), `Resource` (asset_cache.rs),
  `SharedUri`, `ImageFormat`, `Image` (platform.rs), `ImageSource` (img.rs).
- `elements.rs`: the list enums and `ListOffset` (list.rs, uniform_list.rs),
  `AnchoredPositionMode`, `HoverListenerMode`, `Global`, `EventEmitter`,
  `FluentBuilder` and `Subscription`.

`lib.rs` is ours: the modules and the re-exports the SDK names.

What differs from the published types (the wire carries each):
- `TextStyle.retired_letter_spacing`: the place of a field the app no longer draws, kept because a
  style crosses by its fields' places.
- `Background::as_linear_gradient`, the gradient's payload read back.
- `TextInputConfiguration.virtual_keyboard` and `.secure`, with `VirtualKeyboard`.
- `ImageSource` has no `Custom` loader: one needs a window, which a view has not.
- `dead_code` and `unused_mut` are allowed: what the cuts leave unused stays as
  published.

On a bump, take the same files from the new archive, cut the same runtime, and
check that view-wire's goldens stay byte for byte (`cargo test -p view-wire`):
they are the wire's shape, and a moved type shows there.
