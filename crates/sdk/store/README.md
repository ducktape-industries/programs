# store

optional typed storage over `program`'s contexts: the `Map`/`Set`/`Item` descriptors
with `KeyCodec`, and `PageRequest`/`PageResponse`
(`PageRows` for a listing readers follow: it says no height, so it reads the same until a row moves).
`Renamed` keeps what each renamed program became, so a rename is the same work whatever number of
rows name it: a program id in a key goes through `stored` when it is written and when it is read,
one in a value is written as it is and read through `now`, and the program's `renamed` hook calls
`follow`.
`labels` is the link_previews contract every
program answers for its own duck:// paths: `LinkPreviews { paths, page }` asked, `Labels` (a page
of `(path, label)`) answered, `answer(ctx, ask, label)` the one handler, which answers a blank
label as none so a reader keeps the link's address. `standings` is the link_standings contract a program
whose links name things that get finished answers for the same paths: a `Standing` each (how far the
thing has got, `Stage`, and since when), none for a path that names nothing finishable. A thing held says by
what (`On`): an account's or several accounts' next move, words of the program's own, or a duck:// link, which
a reader names by that link's own `link_previews`, so no program words another's things. With feature `json`,
`query` writes a reader's ask and `page` reads its answer. `progress` is the link_progress contract a
program whose links name things that move on their way to an end answers for the same paths: a
`Progress` each (title, who does it, its line now, its stages and the one under way, how it ended),
none for a path that names nothing of the kind. It announces at the thing's address what changes that
answer, and a `ProgressAsk` lets a reader that knows no program's queries carry the question. `within` fits a
`Progress` in a room of bytes: its line gives way first, then its title, then its stages. A read takes `&QueryCtx` (an
`&ExecCtx` serves it), a write `&ExecCtx`. A view links it and calls none of it
