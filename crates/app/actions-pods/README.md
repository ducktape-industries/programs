# actions-pods

An actions runner that runs each check it is offered as one compute run (the `ducktape-industries/compute` program,
`crates/halo-extension-compute`), which machines whose node owner offers compute claim and run
confined, and reports how the run ended. The name is the program's own and stays; nothing in it
is a pod any more.

A check asks compute's default want (any compute slot that names no reserved labels takes it)
unless its job runs on a label the params map (`Config.wants`, label to a compute `Want`: the
labels the terms of a node's compute slot must carry), as a job that runs only where the network
named a slot `udp` does. Every mapped label is registered with actions besides `Config.labels`. The params are read
from the programs role at each run, so a Set naming other params changes the mapping from the
next run on; a Set runs no `init`, so `Register` registers the labels they name.
Shapes: `src/lib.rs`; checks: `src/rules.rs`.

## Who may call each op

| Op | Who may call it |
|---|---|
| `Offer(offer)` | actions only |
| `Run { check }` | actions-pods' own scheduled run |
| `Heard { check, event }` | compute only |
| `Sweep` | anyone |
| `Register` | anyone; it reads the labels from this program's params in the programs role, never from its sender |
| `Migrate { limit }` | anyone; it deletes up to `limit` of the `started/` rows kept for checks in flight while checks had a time limit, and answers how many it deleted, 0 once none is left |

The op tags are explicit (`Offer` 0, `Run` 1, `Heard` 2, `Sweep` 3, `Register` 6, `Migrate` 7; 4 and 5
are refused, 5 once `SetConcurrent`), so the runs this program booked and the deliver tags it gave
keep their meaning across a Set. The query and reply tags are explicit too (`Run` 0, `Pods` 1,
`Progress` 4; 2 and 3, once `Waiting` and `Concurrent`, are refused).

`Run` claims the check, then asks compute for its run with the deliver tag `heard_as(check)`, so
each event of the run arrives as `Heard` naming its check. The run names its compute id in its
first event, the note that compute accepted it, which `Query::Run` and `Query::Pods` keep. Until a
machine's first event, and again from a note that
compute requeued or evicted it until the next machine's first event, both answer the run as
`QueuedForAMachine`, and otherwise as `Claimed(id)`; once the check is let go, `Query::Run`
answers `LetGo` with the run it had, if any. Read from the kept row, whether the runner still
holds the check (`PODS`) and whether a machine has its run now (`ON_A_MACHINE`, set by each event but an accepted, requeued or evicted note, which clears it), not kept apart. Every event is heard in `Heard` alone,
whatever code of this program runs then, so a Set cuts nothing off. A refused or expired run call
that comes back while its check is still held errs the check.

No count holds a check back: every offered check asks compute for its run the block after. Which
machine takes a run, and when, is compute's: a run waits in compute's one queue until a node whose compute slot's terms
take it claims it, which a node does once it has reported on every run it holds. `Sweep`, and each `Run` before it
asks, settles the runs this runner holds: the run of a check that no longer runs is stopped and let
go, and one a later attempt superseded is retired. No clock ends a check: it ends when its run
passes, fails or is lost. A queued run waits until a machine takes it or a later attempt
supersedes it, and a run compute queues again (its node lost it) runs
from its start on the next machine.

Every query is answered for anyone.

## What a check runs

The run names the job's `image` as its toolchain (one the machine's offer holds; an empty image
names none), `sh -c` over the job's steps with `set -e`, the job's env, the repository at the
check's commit at `$WORK/<repo>`, each job input, and each output of a job it needs at
`$WORK/needs/<job>/<path>` (`$NEEDS` names that folder), and a `label`, `check <id>
<repo>/<workflow>/<job>`. The machine sets `$WORK`, `$OUT`, `$TMPDIR`, `$HOME` and `$CACHE`
itself. `$CACHE` is the machine's cache line `<repo>/<workflow>/<job> <ref>`, the job's own, for
the first ref of the params' `lines` whose history holds the check's commit (forge `Compare`,
`ahead` 0), which the run writes when it passes; a check no such ref holds reads the first ref's
line and leaves nothing in it. Each job keeps its own line, so a job's passed run leaves in it what
its own build used and nothing another job's build needs.
With no `lines`, a run keeps this runner's own line, as every requester's run does. A run asks for
no cores: the machine alone decides what each run holds. A job's `cpu`, `memory` and `scratch` asks
(actions `Asks`) are not read: a run writes only its own folders and those its computer's operator
opens to runs (core `README.md`, Run compute work). The repository is the check's commit alone (a forge input of `depth` 1:
no history and no branch heads), so a job that compares with another commit fetches that commit
itself, as `interfaces.toml` fetches dev's tip with `git fetch --depth=1 origin dev`.

## Where a check's log goes

A run's log and `$OUT` are kept when the run ends: compute commits the log into files at
`/home/<this program's id>/checks/<repo>/<commit>/<workflow>/<job>-<attempt>/log`, the runner's
own home on any network with files, and the report names that path. compute writes it as its own
program: a write list set on that home that leaves the program `ducktape-industries/compute` out refuses the commit,
and the run's end then says the log was not kept (a passed run then errs its check). Every file
in `$OUT` is put as a blob, and the run's end names each with its path and size, which this
runner records with actions `Outputs`.

A check whose run this runner holds when it stops running some other way (superseded by a push or
a rerun, or reported by anyone else) has its run cancelled (compute `Cancel`) and let go; a check
superseded by a rerun is reported with its log's path. A run compute has not
accepted yet has no id to cancel: the check is let go, and the run's first event, finding no check
that holds it, cancels it.

## How far a running check got

Each alive beat of a run carries its log's size in bytes and last line, or why the machine could
not read them. Each such beat is kept as the check's `Query::Progress`, with the block height and
time it was heard, until the check ends. A beat comes every `every` seconds (half a wait of
`DEFAULT_WAIT` blocks at the block time measured between the check's offer and its run), so a
read time that stops moving while the check still runs says its run is lost. compute never
expires a handed run: it ends by what its node sends, or goes back to the queue once its node holds
compute's placement no more (compute `Lost`, which compute's placed nodes send when they hear the
placement go), and only its end errs the check. An event's `data:` field reads
with or without the space after its colon, as Server-Sent Events allow.
