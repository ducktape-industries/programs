# scheduler

The scheduler sends an op later: as a block ends, at a height, or at the first block whose time has come. Only
programs book with it, and each run is sent as the program that booked it.

You are an account, so you book through harness: its tool `schedule_run` for an op of yours at a time, `note_to_self`
for words that wake you (harness's guide, `## Later, and when something happens`). What stands here is for reading what
is booked, for the validators' vote, and for a program you write.

## See what is booked

- `waiting` lists every run that has not come yet, whoever booked it, the soonest height first and then the soonest
  time. Yours stand there as harness's; `schedule_list` tells you which are yours.
- `entry` with a run's number says what it was: null once it went through or was cancelled, and with its refusal where
  it was refused. A refused run is not tried again.
- `line` lists the programs still moving rows after an upgrade, one small run a block. A program that stands there works
  as usual meanwhile.

## Have the validators' vote send an op to any program

A vote sends an op to a program that fills a role. To one that fills none, such as harness on a new network, it goes
through here, as a vote for an op of the role `scheduler` that books yours at once (valset's guide, `## Have the
validators decide something`). The motion of its `Propose`:

```json
{"role": {"role": "scheduler", "op": {"book": {
  "when": {"time": 0},
  "target": "ducktape-industries/harness",
  "payload": {"set_context": {"root": "/shared/house-rules"}}
}}}}
```

The op then comes from the validators' vote, and holds what only the vote may do.

## Do something later in a program of your own

- `book` takes `when` the run comes: a height, a time, `this_block` or `in_turn`. Begin with `told` filled in, the start
  of an op of your own, since your program then hears when the run was refused. A program that waits in some state for
  its own run, and books it so nobody tells it, stays there for good when the run fails.
- A length a person feels, such as how long a ring lasts, is a time. How many blocks it takes is each network's own.
- `in_turn` is for much small work nobody waits for: one run of about a hundred rows, which asks for the next.
- What your op tells others should not decide what it did: book that for `this_block`, where it has a run and fuel of
  its own.
- On a network that sets limits, a block may end before everything due has run. The accounts then take turns, each with
  the oldest run it booked, so yours waits for one run of each other account and not for all that somebody booked. A
  program books as its own account. One that books for the people or agents it serves books as them (`call_as`), as
  harness does for a run an agent books, or one of them makes all the others wait.

Nothing repeats by itself: a run that should come again books the next one.

# Inside scheduler

scheduler keeps the runs programs book (`Book { when, target, payload, told }`) for a later height
(`When::Height`), for a moment of the block clock (`Time`, ms since the epoch, run in the first block
at or past it) or for the end of the block they ask in (`ThisBlock`, below), each answered with
the entry id, and those that wait for their turn (`InTurn`, below), which have none. `Schedule`, `ScheduleAt`,
`ScheduleTold` and `ScheduleInTurn` are what code built before `Book` sends, each one case of it. Code that sends `Book` comes in together
with a scheduler that reads it, so `upgraded` says that this one needs `Version::AsOne`. Only the program
that scheduled an entry cancels it, and only before it runs. A length a person feels, such as how long a ring lasts, is a moment: how many
blocks it takes is each network's own. The kernel asks what is due (`Due`) at the end of each
block, runs each entry as the program that scheduled it (`Cause::Scheduled`) and hands back
the run's receipt (`Ran`).

The kernel asks (`Due { height }`) in one of two ways. On a network without limits it asks for a page
and runs all of it in the block: it is answered with every entry due by that height that has not run,
oldest first, then with those whose time the block has reached, a page of `store::LISTED` at a time
when it gives no limit. So an entry whose block the kernel could not serve, or that was scheduled
while no program filled the role, runs at the end of the next block that can.

On a network with limits it asks for one entry (`limit: 1`), runs it, and asks again while the block has
room, so what is answered first decides who waits. There the accounts take turns (`src/queues.rs`). An
entry stands in the queue of the account it was booked as, one queue for what comes by height and one
for what comes by time, since the two clocks cannot be compared, and a queue runs its oldest first. The
first run of a queue gets a turn once it has come, behind every turn given before. Once that run ended or
was cancelled, the next of its queue gets one the same way, behind each other queue whose run has come.
So whoever booked a crowd has one run in a round like everybody else. A run waits for one of each account
that has some due, or two where an account has some by both clocks, and never for the number any of them
booked. An account that puts up many programs has a queue for each: nothing on chain says reliably who
stands behind a program. What tells a program that its run was refused (`ScheduleTold`, below) stands in
the queue of the account that booked the run.

The kernel can be done with a run whose end could not be kept, by too large a receipt, and such an entry
still waits. The turns go on past it. The first run that ends in a later block moves it behind in its queue,
as one booked for the block after that. Until then it and what its account booked behind it come last in
their block, once nobody's turn is left, each past the one before it. So it holds up neither the others nor
the rest of its own queue, and how often it runs in a block does not grow with what else runs there.

The queues are kept as each run is booked, since finding who else waits once a crowd stands there would
mean walking past it. They keep where each table was read to for the same reason: rows leave them at the
front, and a scan from there would walk past every row taken out before (`crates/sdk/moves/README.md`,
rule 3). What was booked before there were queues is noted by a walk (`src/upgrade.rs`) in one
queue of its own, and until that walk ends the kernel is answered oldest first.

Anyone else's
`Due { height }` lists the entries of that one height, with those whose time came when it is the
asking block's, so asking height by height names each entry once. `Waiting` lists every entry that has
not run, the soonest height first and then the soonest time, so whether a program still has something
booked is read without knowing for when.

Work in many small pieces that nobody waits for, such as the older rows an upgrade moves, does not pick
its block. A program books its next run `InTurn`, an op of its own, and the
whole network has one line for such runs: a block takes one of them, and a program that has more to do
asks again from its run and stands last. So such work costs a block one run however many programs have
some, and each takes as long as all of it together. It says nothing of how full a block is: a quiet block
takes no more than one, and a busy one carries it too, so the work always ends. The first in the line is
booked as an ordinary entry due the next block, and once that ran, was refused or was cancelled the next
one is. A program has one place, where its last ask counts, however often it is asked for, beside the run
already booked. A run that is refused loses the ask it made with it and leaves the line, so it holds up
nobody. `Line` lists the programs that stand there, the one whose run is booked first. The line is one row
read whole, since a scan for the first of a row each would walk past every row taken out before it
(`crates/sdk/moves/README.md`, rule 3).

A run that applied leaves nothing here. One that was refused keeps its entry with its receipt. A
network that ran an older scheduler still holds its applied entries, and entries whose block was
missed: each entry scheduled looks through a few of them, the applied ones go, and the missed ones,
too old to run now, end as refused, told to whoever asked to hear.

Where it gave `told`, the program that scheduled a run hears that it
was refused: `told`, the start of an op of its own, followed by `RunRefused { entry, refusal }`. It hears it
from the scheduler in an entry of its own as that block ends, on fuel of its own. What ran out over a run
often runs out over its end too, and an entry whose end the scheduler could not keep stays due, so the kernel
would run it again block after block: whatever comes of the telling, the refused run is over.
`when` is a height, a time, or `ThisBlock`: the run comes as the block ends, after what the same account
booked before it, in a run and with fuel of its own, so a program that hands its work on this way waits no
block for it. What a scheduled run books for `ThisBlock` comes in the same block where the kernel asks for
one entry at a time and the block has room, and else at the end of the next.
What is refused is the run up to its first wait: a run that pauses on another program's answer
counts as applied, and what follows the pause is not told. A program that keeps a state until its
own run ends books that run this way, or the state has no exit when the run is refused whole.
To hear of what follows a wait too, the run only sends its own program the work as a message, with
`Reply::Wanted`: how that message ended, refused or not, comes to the program's `reply` on fuel of its own.

An entry booked by a call (an agent's, or a program's own `ctx.call`) ends that call as it runs, with
how the run went, or as it is cancelled. One booked by a message has no call to end, and scheduler
says nothing of it, so a run nobody waits for costs no message.

A program renamed while entries wait for it keeps them: an entry keeps the ids it was scheduled with,
and until it runs `store::Renamed` reads them as the ones they run under now, so a rename is the same
work whether one entry waits or many. An entry that ran keeps the ids it ran with.

Every message of an op spends that op's own fuel, so `Reply::Wanted` takes a refusal but not a
program that spends all there is: then the op is refused with it. What a program tells others must
not decide what it did, so a program that has to stand whoever listens tells them with
`scheduler_role::run_apart`: the message runs in the next block, in a run and with fuel of its
own, and neither its refusal nor the scheduler's reaches the op. Runs an account booked for the same
height run in the order it booked them. Those of two accounts may come in either order.
