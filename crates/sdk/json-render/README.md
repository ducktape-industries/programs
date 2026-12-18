# json-render

[json-render](https://json-render.dev) 0.21.3 drawn natively in GPUI, for any view: a model
writes a spec, and the view draws it with the design kit on the desktop and the phone, light
and dark, filling it in as the spec streams.

## The spec

A spec is json-render's flat tree: `root` names an element, `elements` holds each by key
(`type`, `props`, `children`, `visible`, `on`, `repeat`, `watch`), and `state` seeds the state
model. `Hydrator::feed` reads it from:

- SpecStream: JSONL RFC 6902 patches (`{"op":"add","path":"/elements/a","value":{..}}`), one per
  line. Each time the source grows, only the lines not yet applied are applied; a last line cut
  off mid-stream waits for its newline, unless it already reads whole.
- A whole JSON spec, read as far as it has come while it streams: an open string is closed where
  it stops, anything after the last whole value waits.
- The nested tree a model may write (`children` holding elements), made flat as json-render's
  `nestedToFlat` does.

A chat message carries a spec in a fenced block whose language is `spec` (json-render's own
inline fence) or `json-render`. A file whose name ends in `.spec.json` is one spec (or its
SpecStream), which Files draws as its screen (`Preview::Spec` in the view SDK's `file_preview`).

## What it does

- Props resolve `$state`, `$bindState`, `$bindItem`, `$item`, `$index`, `$cond`/`$then`/`$else`
  and `$template`. `$computed` names a host function this renderer has none of, and resolves to
  null.
- `visible` takes the documented forms: `$state`/`$item`/`$index` with `eq`, `neq`, `gt`, `gte`,
  `lt`, `lte`, `not`, an array (all), `$and`, `$or`, `true`/`false`.
- `repeat` draws the children once per item of a state array.
- Actions: `setState`, `pushState` (`$id`, `clearStatePath`), `removeState`, `validateForm`, and
  `op`, which sends a program op (`{"program": "chat", "op": {..}}`). An `op`, and any action
  with `confirm`, waits on an approval card in the drawn spec until the reader approves it; the
  host view sends an approved op through `Hooks::submit`. `onSuccess.set` writes after an action.
  An `op` settles by what it sends (its program and resolved op), not by where its button sits:
  a button whose press would send it shows Sending… once approved,
  Approved once the host says it sent (`Surface::sent`; a failed send offers it again) and
  Cancelled once cancelled or rejected, instead of offering it again. Such a button sits at the
  right with a Reject beside it, which settles the op Cancelled without asking
  (`Surface::reject`). A host keeps what settled (`Surface::settled_kept`, `Surfaces::settled`)
  and gives it back (`Surface::keep_settled`); `Hooks::settled` hears a cancel or a reject.
- `watch` runs its actions when a watched state path changes.
- Form checks: json-render's built-in check functions, shown under a field once it is touched
  (on change, or for `blur` fields on Enter or `validateForm`).
- `validate` checks a spec against the catalog: unknown components, missing or mistyped props,
  unknown actions, a missing root, and children that are not elements. A complete spec draws an
  element with problems as its problems.

## The catalog

`CATALOG` is `@json-render/shadcn/catalog` at 0.21.3, all 36 components with their props and
events, plus `Metric` (a labelled figure, formatted as a number, currency or percent). Each is
drawn through `view::design`.

## Drawing one

A view keeps a `Surfaces` (a handle; `#[serde(skip)]` in its snapshot) and draws a spec with

```rust
let surface = self.surfaces.get(&key);
json_render::render(&surface, &key, &source, &ladder, &theme, &hooks, cx)
```

where `source` is the spec text so far. The surface keeps the hydrator, the state model, each
field's text, what is open and the action waiting for approval, between renders.
