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

A network that fills no scheduler role books nothing: its upgrade still moves the first page, and the
rest goes on from the place kept at each `CarryOn` or upgrade.

`init` calls `founded`, since a network founded with this code has no older rows. How far each walk
has come is kept under its name in `moves/`, so an upgrade runs only the walks a network hasn't
finished, however many versions it passed over.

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
   stored key: renaming one walks again.
2. Until its walk ends, the program is asked over rows it hasn't reached yet, so what reads them
   answers for both.
3. A table no code reads any more is let go by a `Move` whose page is `clear`. A page that keeps its
   own place answers `more`; one that answers its place in a shape of its own reads it back with
   `cursor`.
4. A program that declares its `TABLES` lists `moves::TABLES` among them.
5. Size a page by the rows it writes, not by the rows it reads. A walk runs a page in every block
   until it ends, nobody can pause it, and everyone's frames wait for the same blocks. Where one row
   read can write many, count the writes and end the page once they reach its size. pages' walk over
   words took 200 blocks a page, however many words they held, and kept duckpond at 0.4 blocks a
   second for minutes; a page of it now ends with the block that brings it to 500 word rows. A blob the
   program holds goes on another line with `blob_hold_on`, which reads none of its bytes.

A program tests its walks with `walked`, which runs every page over the rows a test keeps as an
earlier build left them and fails on a refusal.
