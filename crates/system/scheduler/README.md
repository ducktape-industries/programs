# scheduler

scheduler keeps the runs programs schedule for later heights (`Schedule { height,
target, payload }`) or for a moment of the block clock (`ScheduleAt { time, target,
payload }`, ms since the epoch, run in the first block at or past it), each answered with
the entry id; only the program that scheduled an entry cancels it, and only before it
runs. A length a person feels, such as how long a ring lasts, is a moment: how many
blocks it takes is each network's own. scheduler lists what is due (`Due`), and keeps each run's
receipt, which the kernel hands it (`Ran`) after it runs the entry at the end of its
block as the program that scheduled it (`Cause::Scheduled`)

With `ScheduleTold { when, target, payload, told }` the program that scheduled a run hears at once
that it was refused: `told`, the start of an op of its own, followed by `RunRefused { entry, refusal }`.
What is refused is the run up to its first wait: a run that pauses on another program's answer
counts as applied, and what follows the pause is not told. A program that keeps a state until its
own run ends books that run this way, or the state has no exit when the run is refused whole.
