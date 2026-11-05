# pages

Each page as rows of blocks, and every edit a small op on one block id. Two people editing one
page write different rows, or the same block's row in turn: neither re-sends the page, and a text
edit made against an older revision of a block is carried over the edits that landed since
(consensus orders every op, so the program is the one place edits are transformed; no CRDT).

## State

Every table is keyed by page first, so one page's rows are one prefix.

- `page/` — each page: its place (`Shared`, or `Home(account)`), the page it is under, who made it,
  and the seq of its latest edit.
- `block/` — each block: its parent and position, kind, text, marks, tokens, to-do state and
  revision. Block 0 is the page's title.
- `order/` — each parent's children by position. A position is a byte key between its neighbours'
  (`order::between`), so placing a block writes its own row, never a list in its parent.
- `log/` — the splices that made each block revision, for carrying an older edit over them.
- `feed/` — each op's changes as they landed, by seq, with the op's `tag`: what a follower applies.
- `placed/` — each place's pages, listed in one paged read (each page names its parent).

The log and the feed keep an entry for 256 blocks after it lands (`KEPT_FOR_THE_FRAME_ANCHOR_WINDOW`),
the anchor window a frame lands within (core `crates/kernel/host` `ANCHOR_WINDOW`). Each write
drops up to two expired entries of what it writes to. An edit whose revision needs an entry the
log let go is refused `stale`: the client reads that block again and rebases. A follower whose
seq the feed let go is answered `Behind` and reads the page again.

## Text

Offsets are UTF-8 bytes; one inside a character is refused. `text::transform` carries one splice
list over another read at the same text: text both sides insert at one offset keeps the landed
text first, and a stale delete keeps what was typed inside its span since. Either side carried
over the other ends on one text, so a client that carries its pending edits over what it hears
lands where the program lands them. Marks and tokens move with every edit: bold, italic and
strike take in what is typed at their end, and a token an edit cuts into is gone.

## Ops: who may call each

- `CreatePage { page, place, parent, title }` — any account into `Shared`; into `Home(a)`, only
  account `a`. The id is the caller's; a taken one is refused.
- `Edit { page, tag, edits }` — any account on a `Shared` page; on a `Home(a)` page, only `a`. The
  edits apply in order, all or none, each on one block id: `Insert`, `EditText`, `Mark`, `Move`,
  `Remove` (with its children), `SetKind`, `SetChecked` (to-dos). Answers each edit's block
  revision after it.

## Queries (anyone)

- `Page { page }`, `Blocks { page, list }` (a page of block rows), `Since { page, after, limit }`
  (feed events after a seq, or `Behind`), `Placed { place, list }` (a place's pages, each with
  its parent and title).
