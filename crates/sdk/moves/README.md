# moves

What a program's older rows need from its new code, and how it gets done with nobody sending an op.

A program lists its walks in its `upgrade` module as `MOVES`, each a `Move { name, page }`: `page` moves
a bounded page of rows from a cursor and answers the next cursor, none at the end. `carry_on` runs
one page of the first walk that isn't done and, while any is left, books the program's own `CarryOn`
op for the next block through the scheduler role. So a program calls it twice:

- `Program::upgraded` calls it as new code lands: the first page moves in that block, before any
  frame. A page or a booking it refuses undoes the upgrade, and the old code goes on. On a network
  that took the code before the protocol version that calls it, that version's first block is where
  the walks start, and until then the program answers over the older rows.
- its `CarryOn` op calls it for each page after. Anyone may send it, which only moves the next page
  sooner. A booked page that is refused is not booked again: the next `CarryOn`, or the next
  upgrade, goes on from the place kept.

**Work that asks a role begins once that role answers.** A block that lands several programs runs each
one's `init` or `upgraded` under the roles as they stood before it. So a program landing beside the one
that fills a role it asks finds the role empty, and what it registers there goes to nobody, with
nothing refused. The one that fills it may also land later than the block it was asked for: from
protocol version 17 on, new code waits until the validators have prepared it, however long that is. A
program whose landing work or walks ask a role therefore names it in `ASKS`, beside its `MOVES`, and
hands that work to one of two calls:

- `land`, from `init` and `upgraded`. The work runs at once where every role in `ASKS` is filled, else
  the program's own `CarryOn` is booked for the next block: the block a program lands in does not show
  it which roles the others landing there fill.
- `after_landing`, from `CarryOn`. While a role in `ASKS` is empty and the programs role lists a change
  that is due, still waits and brings that role, the work stays unstarted, its walks unmarked, and
  `CarryOn` is booked for the next block again. The work runs once the role is filled, once that change
  has ended without landing, or at once where no such change waits: a role nobody brings holds nothing
  back.

It asks each block instead of waiting to be told, since the empty role may be subscriptions, the one
that would tell it. Where the programs role gives no answer, no change is taken to wait.

- What a program registers at such a role (a subscription, its keep hooks) goes in what `CarryOn`
  runs, and is safe to send again.
- What it sends a program by name goes out as it lands, outside `land`.
- An `init` that waits leaves its walks unmarked, and they pass over its empty tables.
- The roles every network is founded with (scheduler, identity, ownership, halo) go unnamed.

A network that fills no scheduler role books nothing: its upgrade still moves the first page, and the
rest goes on from the place kept at each `CarryOn` or upgrade.

`init` calls `founded` where its work runs at once, since a network founded with this code has no older
rows. How far each walk has come is kept under its name in `moves/`, so an upgrade runs only the
walks a network hasn't finished, however many versions it passed over.

**A walk stays until no network needs it.** A network may pass over any number of versions and meet
only the newest code, and it runs only the walks that code still carries. A walk deleted because the
networks its builder can see have run it leaves every other network's rows where nothing reads them,
and nothing says so there. So `walks.txt` lists every walk by program. `walked` fails where a
program's `MOVES` are not the ones listed, and a line goes only once no network can still hold the
rows, which the change that takes it out has to show. In the same way
`crates/sdk/founding/retired-tables.txt` says what became of the rows of each table a program stops
declaring: writing the interfaces again fails until it does.

Adding a walk:

1. Append a `Move` under a name the program never used, and its line to `walks.txt`. A name is a
   stored key: renaming one walks again. A walk that packs a table takes its name from the table
   (`TABLE.walk()`), whose reads start at the place kept under it.
2. Until its walk ends, the program is asked over rows it hasn't reached yet, so what reads them
   answers for both.
3. A table no code reads any more is let go by a `Move` whose page is `clear`. A page that keeps its
   own place answers `more`; one that answers its place in a shape of its own reads it back with
   `cursor`.
4. A program that declares its `TABLES` lists `moves::TABLES` among them.
5. Size a page by the rows it writes or removes, not by the rows it reads. A walk runs a page in every
   block until it ends, nobody can pause it, and everyone's frames wait for the same blocks. Where one
   row read can write many, count the writes and end the page once they reach its size. pages' walk
   over words took 200 blocks a page, however many words they held, and kept duckpond at 0.4 blocks a
   second for minutes; a page of it now ends with the block that brings it to 500 word rows. A removed
   row costs as much as a written one, as the state's commitment works through each. activity's walk
   into packs took 500 rows a page: its own run was 5 ms, but committing them took 0.35 s of every
   block and up to 2.2 s while the disk was cold. A page of `bring` is therefore 100 rows, for every
   packed table, and no caller picks another number. A blob the program holds goes on another line
   with `blob_hold_on`, which reads none of its bytes.
6. Leave the rows someone owns (a `Map<_, Owned<_>>`, or any key an earlier build claimed) to their
   owner. A page after the first runs as the program's own account, and ownership refuses it there as
   it would anyone else, so the walk stops at that row on every network that still has one. An op the
   owner sends removes such rows. To another program they go by ownership's `Offer` and `Take`, the
   way chat's history went to conversations.

7. Send nothing that may be refused. What a page sends with `Reply::None` is part of the page: a refusal
   undoes it, and the walk stops at that row on every network that has one, with a refused run in the
   scheduler as its only trace. An op sent as an account (`emit_as`) is refused where that account is
   suspended or revoked, so ask first whether it still acts, as harness' walk over old waits does.
   `walked` runs the pages alone and delivers none of what they send, so a page that sends is also
   tested on a chain.

A program tests its walks with `walked`, which runs every page over the rows a test keeps as an
earlier build left them. It fails on a refusal, and on a page that makes, changes or removes a row
someone owns.
