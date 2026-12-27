# scheduler

scheduler keeps the runs programs schedule for later heights (`Schedule { height,
target, payload }`), for a moment of the block clock (`ScheduleAt { time, target,
payload }`, ms since the epoch, run in the first block at or past it) or for the end of the
block they ask in (`ScheduleTold` with `When::ThisBlock`, below), each answered with
the entry id, and those that wait for their turn (`ScheduleInTurn`, below). Only the program
that scheduled an entry cancels it, and only before it runs. A length a person feels, such as how long a ring lasts, is a moment: how many
blocks it takes is each network's own. The kernel asks what is due (`Due`) at the end of each
block, runs each entry as the program that scheduled it (`Cause::Scheduled`) and hands back
the run's receipt (`Ran`).

The kernel's `Due { height }` is answered with every entry due by that height that has not run,
oldest first, then with those whose time the block has reached, a page of `store::LISTED` at a time
when it gives no limit. So an entry whose block the kernel could not serve, or that was scheduled
while no program filled the role, runs at the end of the next block that can. Anyone else's
`Due { height }` lists the entries of that one height, with those whose time came when it is the
asking block's, so asking height by height names each entry once. `Waiting` lists every entry that has
not run, the soonest height first and then the soonest time, so whether a program still has something
booked is read without knowing for when.

Work in many small pieces that nobody waits for, such as the older rows an upgrade moves, does not pick
its block. A program asks for its next run with `ScheduleInTurn { payload }`, an op of its own, and the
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

With `ScheduleTold { when, target, payload, told }` the program that scheduled a run hears at once
that it was refused: `told`, the start of an op of its own, followed by `RunRefused { entry, refusal }`.
`when` is a height, a time, or `ThisBlock`: the run comes as the block ends, after what was booked
before it, in a run and with fuel of its own, so a program that hands its work on this way waits no block
for it. The kernel runs what is due one entry at a time while the block has room, so what a run books for
`ThisBlock` comes in the same block too, and what no longer fits comes at the end of the next; one
booked by a run whose time came, which the kernel runs last, comes at the end of the next as well.
What is refused is the run up to its first wait: a run that pauses on another program's answer
counts as applied, and what follows the pause is not told. A program that keeps a state until its
own run ends books that run this way, or the state has no exit when the run is refused whole.

An entry booked by a call (an agent's, or a program's own `ctx.call`) ends that call as it runs, with
how the run went, or as it is cancelled. One booked by a message has no call to end, and scheduler
says nothing of it, so a run nobody waits for costs no message.

A program renamed while entries wait for it keeps them: an entry keeps the ids it was scheduled with,
and until it runs `store::Renamed` reads them as the ones they run under now, so a rename is the same
work whether one entry waits or many. An entry that ran keeps the ids it ran with.

Every message of an op spends that op's own fuel, so `Reply::Wanted` takes a refusal but not a
program that spends all there is: then the op is refused with it. What a program tells others must
not decide what it did, so a program that has to stand whoever listens tells them with
`scheduler_contract::run_apart`: the message runs in the next block, in a run and with fuel of its
own, and neither its refusal nor the scheduler's reaches the op. Runs booked in one block for the
same height run in the order they were booked.
