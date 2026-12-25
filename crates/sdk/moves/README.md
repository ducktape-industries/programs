# moves

What a program's older rows need from its new code, and how it gets done with nobody sending an op.

A program lists its walks in its `upgrade` module as `MOVES`, and names them in `Program::WALKS`, each a `Move::new(name, page)`: `page`
moves a bounded page of rows from a cursor and answers the next cursor, none at the end. `carry_on` runs
one page of the first walk that isn't done and, while any is left, books the program's own `CarryOn`
op for the next block through the scheduler role. So a program calls it twice:

- `Program::upgraded` calls it as new code lands, right after `upgraded`, which says which walks begin
  again (below): the first page moves in that block, before any frame. A page or a booking it refuses undoes the upgrade, and the old code goes on. On a network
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

**A walk begins again after older code ran.** A network may take new code, go back to the code before
it and take the new code again. What the older code wrote in between no walk has met, though each says
that it ended. So every landing asks the code that ran before it which walks it made, which that code says
in its interface (`Program::WALKS`), and a walk it does not name begins again. Code built before programs
said so tells it by the tables it keeps, which a walk's own words are held against:

- `.into(tables)`: the tables the walk fills. Code that does not keep every one of them left its rows out.
- `.out_of(prefixes)`: the older tables the walk empties. Code that kept one may have filled it again.
- A walk that says none of these begins again: such code can't tell whether it knew it.

What a walk that begins again first takes away:

- `.whole_at(mark)`: the row that says everything is walked, the program's own beside `moves/`. It goes
  in the block of the landing, whichever walk's turn it is, so that what reads the index goes back to
  the table itself until the walk ends. Every such mark is named: a walk that finds its own standing
  does nothing.
- `.refilling(tables)`: `.into`, for tables that hold nothing but what the walk can note again from
  other rows, such as an index. They are cleared before the first page, 200 rows a run, since a row
  the older code changed or removed still stands in them. Each run goes on after the last row removed,
  and the one that reaches the end looks once more from the front, for what was written there
  meanwhile. One with no mark reads short from then until the walk ends.
- `.clearing(tables)`: what is cleared where that is not all the walk fills, such as the place a walk
  keeps for itself.

`upgraded(ctx, MOVES, from)` does this with the code the kernel names, and `carry_on` with the code each
landing since it last asked had replaced, as the programs role lists them. So a network that goes back
through several builds is asked about each, and one that calls no upgrade yet is served by the `CarryOn`
sent after a Set. A program that never asked before, as every one built before this, asks about its own
newest landing alone: what a return before that one left out stays out. Code that is no longer held, or
says no tables, counts as having known nothing.
A walk therefore runs safely twice: over rows it already moved it leaves them as they are.

**Going back can still lose what a walk took out.** The older code finds the tables a walk emptied
empty: once `watches let go` ran, an older forge tells none of the programs that watched it. What reads
a table let go registers there again, or the network goes back before it lets the walks run.

**A walk stays until no network needs it.** A network may pass over any number of versions and meet
only the newest code, and it runs only the walks that code still carries. A walk deleted because the
networks its builder can see have run it leaves every other network's rows where nothing reads them,
and nothing says so there. So `walks.txt` lists every walk by program. `walked` fails where a
program's `MOVES` are not the ones listed, and a line goes only once no network can still hold the
rows, which the change that takes it out has to show. In the same way
`crates/sdk/founding/retired-tables.txt` says what became of the rows of each table a program stops
declaring: writing the interfaces again fails until it does.

Adding a walk:

1. Append a `Move` under a name the program never used, and its line to `walks.txt`. The walks run one
   after the other in the order listed, and one over millions of rows takes days, so a walk that a person
   waits for stands before those that only make rows smaller. A name is a
   stored key: renaming one walks again. A walk that comes to fill another table takes a new name, since
   code that names the old one filled less. Say with it which tables it fills or empties and which mark it
   leaves, so that it begins again where it has to. A walk that packs a table takes its name from the table
   (`TABLE.walk()`), whose reads start at the place kept under it.
2. Until its walk ends, the program is asked over rows it hasn't reached yet, so what reads them
   answers for both.
3. Tables no code reads any more are let go by a `Move` whose page is `clear`, one after the other, or
   `clear_range` for a part of one. `take` does the same and hands over the rows it removed, for a
   page that puts them elsewhere. Each answers the last row it removed, and the next page goes on
   after it. A page that removes rows never starts from the front of their table again: a removed row
   stays in the store until its files are merged, so each page would walk past every row the pages
   before it took. harness' walk over old waits did, and its run grew from 70 ms to 300 ms of every
   block over 180,000 rows. A page that keeps its own place answers `more`; one that answers its place
   in a shape of its own reads it back with `cursor`; one over the rows of one table answers `batch`'s
   own. A page is handed exactly what the page before it answered, so after `more` it gets a place
   that names no row, which chat's page takes to mean that the history is handed over. A walk that
   answered `more` in an earlier build and names a row now reads its place through `row`.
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
earlier build left them, and then every walk once more from its start. It fails on a refusal, on a page
that makes, changes or removes a row someone owns, and where the second time leaves any row other than
the first did.
