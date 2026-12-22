# scheduler

scheduler keeps the runs programs schedule for later heights (`Schedule { height,
target, payload }`) or for a moment of the block clock (`ScheduleAt { time, target,
payload }`, ms since the epoch, run in the first block at or past it), each answered with
the entry id; only the program that scheduled an entry cancels it, and only before it
runs. A length a person feels, such as how long a ring lasts, is a moment: how many
blocks it takes is each network's own. scheduler lists what is due (`Due`), and keeps each run's
receipt, which the kernel hands it (`Ran`) after it runs the entry at the end of its
block as the program that scheduled it (`Cause::Scheduled`)
