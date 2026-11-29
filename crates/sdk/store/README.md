# store

optional typed storage over `program`'s contexts: the `Map`/`Set`/`Item` descriptors
with `KeyCodec`, and `PageRequest`/`PageResponse`. `labels` is the link_previews contract every
program answers for its own duck:// paths: `LinkPreviews { paths, page }` asked, `Labels` (a page
of `(path, label)`) answered, `answer(ctx, ask, label)` the one handler, which answers a blank
label as none so a reader keeps the link's address; with feature `json`,
`query` writes a reader's ask and `page` reads its answer. A read takes `&QueryCtx` (an
`&ExecCtx` serves it), a write `&ExecCtx`. A view links it and calls none of it
