# moves

What a program's older rows need from its new code, and how it gets done with nobody sending an op.

A program lists its walks in its `upgrade` module as `MOVES`, and names them in `Program::WALKS`, each a `Move::new(name, page)`: `page`
moves a bounded page of rows from a cursor and answers the next cursor, none at the end. `carry_on` runs
one page of the first walk that isn't done, those `.behind_the_rest()` last ("Adding a walk"), and,
while any is left, asks the scheduler role to run the program's own `CarryOn` op when its turn comes
(`Book`, `InTurn`). The whole network has one line for
such runs and a block takes one of them, so however many programs walk at once, a block carries one
page, and two walks take as long as both together
([scheduler](../../system/scheduler/README.md)). A program calls it twice:

- `Program::upgraded` hands it to `land` as new code lands, right after `upgraded`, which says which walks
  begin again (both below): the first page moves in that block, before any frame, or as soon as nothing
  older runs beside the new code. A page or a booking refused in that block
  undoes the upgrade, and the old code goes on. On a network below the protocol version that calls it,
  code that takes `Upgrade::ctx` is refused; code that takes `Upgrade::may_wait` lands, answers over
  the older rows and walks from that version's first block.
- its `CarryOn` op calls it for each page after. Any account may send it, which only moves the next page
  sooner. A page that is refused is not booked again: the next `CarryOn`, or the next
  upgrade, goes on from the place kept.

**Work that asks a role begins once that role answers.** A block that lands several programs runs each
one's `init` or `upgraded` under the roles as they stood before it, save the ones that land as one
(programs' README, "Changes that land as one"), each of which finds the roles the others take on filled. So
a program landing beside the one that fills a role it asks finds the role empty, and what it registers there
goes to nobody, with nothing refused. The one that fills it may also land later than the block it was asked for: from
protocol version 17 on, new code waits until the validators have prepared it, however long that is. A
program whose landing work or walks ask a role therefore names it in `ASKS`, beside its `MOVES`. Every
program hands that work to one of two calls:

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
- What `init` registers at another program, `upgraded` registers too: the build a network runs may be
  older than the registration, and then nobody made it there
  (`crates/sdk/founding/tests/first_block.rs` compares the two for every program offered).
- What it sends a program by name goes out as it lands, outside `land`.
- An `init` that waits leaves its walks unmarked, and they pass over its empty tables.
- The roles every network is founded with (scheduler, identity, ownership, halo) go unnamed.

**Work that asks another program begins once that one's new code is in.** By rules from before
`Version::AsOne` changes that need each other land one by one, each as soon as its code is prepared
(`Changes` of the programs role says so, `as_one`). A program in that role older than this question can't
say it, and is taken to land them so: it is asked what waits as it knows it (`Scheduled`). What one asks another as it
lands then meets the code from before wherever that other is slower, which refuses a request it does not
know. The refusal would undo the upgrade, and every change that needs it would end with it. So there:

- `land` runs nothing in that block, whatever `ASKS` names, and books `CarryOn` for the next one. At
  height 0 it runs the work at once, since a founding has nothing older beside it.
- `after_landing` keeps the work unstarted while any change is due and has not landed yet.

Either booking goes to the scheduler that runs right then, which may itself wait in the same round, and an
older one can't read how new code books. So the scheduler here says that it needs `Version::AsOne`
(`Upgrade::lands_as_one`), and what books with it waits for those rules too.

`carry_on` moves no page while a change is due and has not landed yet, by any rules: the programs role may
itself have landed in the middle of such a round, and a page refused there would stop its walk.

A walk that can't wait is `.part_of_landing()`: `upgraded` moves its one page in the block the code
lands in, by any rules. That is for what the new code can't answer a frame right before, and only where
the page asks no other program: compute notes the block from which a computer needs no offer, or it
would hand runs to computers whose owners never offered them. It is not walked again as the round ends.
Every other walk's rows are read right before it ends (rule 2 below).

What `upgraded` sends outside `land` meets the older code all the same. Only what that code knows goes there,
such as a lane opened at halo, or what this landing itself cut off, as with the links crosspond was opening.
`crates/sdk/founding/tests/first_block.rs` upgrades every program offered by such rules, and fails where one
walks in the block it lands in without being listed there.

**Work that comes with an op** and may wait for a later block, as forge's places for the commits of a push do,
is kept in rows and done by `CarryOn` after the walks, or ahead of them where every reader reads what is left, as
with the words of conversations' new messages. The op books that run with `book_apart` for the next block, once
a block: a scheduler that refuses it comes back to the program's `reply` and leaves the op standing, and the
rows wait for the next run booked. An op can leave as much of it as a walk has, so each run keeps its place and
ends as a walk's page does (rules 3 and 5 below), and one that leaves some asks for the next as a walk does
(`scheduler_role::again_in_turn`).

A network that fills no scheduler role books nothing: its upgrade still moves the first page, and the
rest goes on from the place kept at each `CarryOn` or upgrade.

**Whether a network's walks have ended** is read off the scheduler: `Line` lists the programs that wait
for their turn, and a program with a page left stands there, or one whose ops left work (above). One that
isn't there has walked every row, or had a page refused, or still waits for a role or for a change to land (above), whose booked run `Waiting` lists. Its
`CarryOn`, sent by any account, tells which: a page that is still refused is refused to the sender, with the
reason, and otherwise the walk goes on from the place kept, so that a program which then stands in
neither has walked every row.

`init` calls `founded` where its work runs at once, since a network founded with this code has no older
rows. It ends every walk unrun and writes each mark a walk's end would (`.whole_at`, below), or what
reads the index would wait for a walk that never comes. How far each walk has come is kept under its name in `moves/`, so an upgrade runs only the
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

- `.whole_at(mark, written)`: the row that says everything is walked, the program's own beside `moves/`,
  and what writes it as the walk's end does, which a founding does too. It goes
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

A walk that ended while its mark is missing begins again as well. So it stands on a network founded by
code of late December 2026, whose `founded` wrote no mark.

`upgraded(ctx, MOVES, from)` does this with the code the kernel names, and it and `carry_on` with the
code each landing since the program last asked had replaced, as the programs role lists them. So a
network that goes back through several builds is asked about each, and one that calls no upgrade yet is
served by the `CarryOn` sent after a Set. Each landing is taken in once: `upgraded` notes its own as
asked about, which the role lists only after that block's upgrades have run. Beside a programs role older
than `Changes` no earlier landing is read, and the code the kernel names is asked alone. A program that never asked
before, as every one built before this, asks about its own newest landing alone: what a return before
that one left out stays out. Code that is no longer held, or says no tables, counts as having known
nothing.
A program that itself knows a walk's rows went out of date has it begin again with `begin_again`, as
forge does where ownership tells it of hand-overs only from the landing on.
A walk therefore runs safely twice: over rows it already moved it leaves them as they are.

**Going back can still lose what a walk took out.** The older code finds the tables a walk emptied
empty: once `staged squashes by place` ran, an older forge finds none of the squashes staged before. The
network goes back before it lets the walks run, or its people make again what the older code misses.

**A walk stays until no network needs it.** A network may pass over any number of versions and meet
only the newest code, and it runs only the walks that code still carries. It may also take that code in
the middle of a walk. The place kept is the walk's, by its name, and not the code's that kept it: newer
code that carries the walk goes on from there, and newer code that doesn't leaves every row after it.
A walk deleted because the networks its builder can see have run it leaves every other network's rows
where nothing reads them, and nothing says so there. So `walks.txt` lists every walk by program, and
`walked` fails where a program's `MOVES` are not the ones listed. A walk goes only with a line in
`crates/sdk/founding/retired-walks.txt` that says why no network loses rows by it, and
`crates/sdk/founding/retired-tables.txt` says in the same way what became of the rows of each table a
program stops declaring. Writing the interfaces again fails until they do, since the ones committed name
the walks and tables each program had.

**Code that can't look after what older code left refuses to land.** A row can stand for something off the
chain that no walk takes away, as secrets' rows once did for files on a computer. `upgraded` then looks,
before its walks, whether any such row is left, and refuses in words that tell people what to do. The older
code goes on meanwhile and can still do it (`crates/app/secrets/src/vault.rs`). It counts only what can still
be looked after: a row of a computer that is gone for good would keep the network from every later version.

**`CarryOn` is a program's only op for a walk.** Whoever needs the older rows moved is the network that
holds them, while every op stands in the interface of every network founded later, offered to its agents
and never to be taken back. So a walk gets no op of its own that starts or steps it and no query of how
far it came, which stands in `moves/`: once published it would have to stay after the walk is over
(`crates/system/programs/README.md`, "A published op or query stays").
The one exception is blobs: core owns the ops it takes (core `crates/blob/src/contract.rs`), so no
`CarryOn` can be added to them here, and `Index` is its `CarryOn`.

**A walk is what makes an update one that cannot be taken back.** The Software page offers to undo an update
only where the newer code names no walk the one before it did not (`program::schema::judge::no_way_back`,
over `Program::WALKS`), since the older code finds empty what the walk took out. Whatever rewrites older
rows is therefore a `Move`, never code of a program's own beside them: nothing would name that, and the
page would offer to undo what cannot be.

Adding a walk:

1. Append a `Move` under a name the program never used (a test refuses one in `retired-walks.txt`), and its
   line to `walks.txt`, and write `crates/sdk/founding/interfaces` again, which names
   each walk. The walks run one after the other in the order listed, and one over millions of rows
   takes days. Such a walk, where readers answer without it meanwhile and no other walk reads what it
   fills, is `.behind_the_rest()`: it goes on only while no other walk has rows left, so it holds up
   none listed after it. Among the others, a walk that a person waits for stands before those that
   only make rows smaller. A name is
   a stored key: renaming one walks again. A walk that comes to fill another table takes a new name, since
   code that names the old one filled less. So does one whose place takes another shape, unless its page
   reads both: a network in the middle of the walk hands the page the place the older code kept. Say with a
   walk which tables it fills or empties and which mark it leaves, so that it begins again where it has to.
   A walk that packs a table takes its name from the table (`TABLE.walk()`), whose reads start at the place
   kept under it.
2. Until its walk ends, the program is asked over rows it hasn't reached yet, so what reads them
   answers for both.
3. Tables no code reads any more are let go by a `Move` whose page is `clear`, one after the other, or
   `clear_range` for a part of one. `take` does the same and hands over the rows it removed, for a
   page that puts them elsewhere. Each answers the last row it removed, and the next page goes on
   after it. A page that removes rows never starts from the front of their table again: a removed row
   stays in the store until its files are merged, so each page would walk past every row the pages
   before it took. harness' walk over old waits did, and its run grew from 70 ms to 300 ms of every
   block over 180,000 rows. In a packed table a kept place does not help: each row removed looks back
   for its pack, past every pack already emptied before it. activity's walk took the rows of old ids
   so, and its run grew from 0.5 s to 1.6 s in two minutes and halved duckpond's blocks in ten. Rows
   that can be read where they lie stay there: its `SentTo` reads both ids' lists. A page that keeps
   its own place answers `more`; one that answers its place in a shape of its own reads it back with
   `cursor`; one over the rows of one table answers `batch`'s own. A page is handed exactly what the
   page before it answered, so after `more` it gets a place that names no row, which chat's page takes
   to mean that the history is handed over. A walk that answered `more` in an earlier build and names a
   row now reads its place through `row`.
4. A program that declares its `TABLES` lists `moves::TABLES` among them.
5. Size a page by the rows it writes or removes, not by the rows it reads: about a hundred. While any
   walk goes on each block carries a page, a full one too, nobody can pause it, and everyone's frames
   wait for the same blocks, so what a page costs is what every block costs. Where one
   row read can write many, count the writes and end the page once they reach its size, inside that row
   too: files' walk over its commits keeps how far into a commit it came (`dated-to`), since one commit
   can add a whole tree. pages' walk
   over words took 200 blocks a page, however many words they held, and kept duckpond at 0.4 blocks a
   second for minutes; a page of it now ends with the block that brings it to 100 word rows. A removed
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

A program links `scheduler-role` beside `moves`, so that its code says it calls the scheduler and an
update lands after the scheduler that knows `Book`, `InTurn` (`crates/sdk/founding/tests/calls.rs`).

A program tests its walks with `walked`, which runs every page over the rows a test keeps as an
earlier build left them, and then every walk once more from its start. It fails on a refusal, on a page
that makes, changes or removes a row someone owns, and where the second time leaves any row other than
the first did.

A program in another repository keeps its own `walks.txt` there, with one line per walk in the same
order as its moves, for example `ledger: balances by account`. Its test calls
`moves::walked_with(run, MOVES, include_str!("../walks.txt"))` from its source folder. It checks that
list instead of the SDK's and runs the same pages twice. Keep the list with the code: a change of SDK
version must not change which of a program's old rows its test expects to move.

## Rows handed to another program

A walk that gives its rows to another program loses them for good where the other end does not take them
as meant. The networks that run it are at any version of either, so the walk itself keeps this:

- What the walk sends has a name of its own. A request that changes what it means takes a new name, and
  the old one goes on meaning what it did. An older receiver then refuses what it does not know, and the
  row stays where it was; one that knew the name by another meaning would take the row and lose it.
- The new name is also what orders the two. The Software page and release read from the code that the giver
  calls what only the receiver's new code has, and schedule the giver to land after it (`after` in programs'
  `Schedule`). A meaning changed under an old name shows in no code, so nothing orders it.
- Where the receiver needs the giver's new code as well, no order fits, and the two land as one: the
  receiver's new code is in before the giver's walk begins, and where either is refused the rows go back
  with everything else. By rules from before `Version::AsOne` they land one by one, and the walk begins
  after the last of them (above). A receiver whose change did not land refuses the new name, as above.
- A row is deleted here in the frame whose message the receiver applied, or once its answer came. A page
  that is refused leaves its rows and its place, and goes on at the next `CarryOn` or upgrade.

## Telling moved to another place

A program that tells its events at a new place (the subscriptions role in place of a watch of its own)
goes on telling whoever asked for them the old way, until that one says to stop. A network may take the
two programs' updates minutes or weeks apart, and what is told in between where nobody listens is lost:
nobody is refused, and nothing says it was missed.

- The one that hears says when: in the frame that subscribes it at the new place, after subscribing, it
  sends the request that drops its old watch. The one that tells refuses new ones, and drops an old one by
  no guess of its own: a walk knows nothing of the hearer, and an event that is refused doesn't say that
  the hearer has moved. What it may do is ask the subscriptions role, as it is about to tell one, whether
  that program hears everything of the new place by now (`is_heard`), and let the watch go once it does.
  Then a hearer of any age has nothing to send.
- That request has a name of its own, which only a teller that tells at the new place knows. Whether it
  does is the teller's fact, and an old name shows it in no code: a teller that still tells watches alone
  would take it and from then on tell nobody. The new name puts the hearer's update after the teller's, as
  above. The old name goes: a hearer that sends it dropped its watch at the teller from before, and is not put
  on after this one, which no longer answers what it calls.
- The old events keep their shape while a row can still name one.

conversations asks, and files and forge wait for the request (`DropWatch`).
