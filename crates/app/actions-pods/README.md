# actions-pods

An actions runner that runs each check it is offered as a run of a compute
machine (`ducktape machine run`, core `bin/node/src/machine`), which it
reaches through egress, and reports how the run ended. It calls egress's
`compute-builds`, a service routed through resources kind `compute` whose
route needs the offer label `runner=landlock`, so a check runs only on a
compute machine, never on an offer of another runner of that kind. The name is the program's own and stays;
nothing in it is a pod any more.

A check whose job runs on a label the params map (`Config.services`, label to egress service)
starts its run through that service instead, such as one whose route names the providers a job
trusts (resources `Selector::Provider`); the run's later requests name it by its tag, which any
route of the kind finds. Every mapped label is registered with actions besides `Config.labels`.
The params are read from the programs role at each run, so a Set naming other params changes the
mapping from the next run on; a Set runs no `init`, so `Register` registers the labels they name.
Shapes: `src/lib.rs`; checks: `src/rules.rs`.

## Who may call each op

| Op | Who may call it |
|---|---|
| `Offer(offer)` | actions only |
| `Run { check }`, `Resume { check }` | actions-pods' own scheduled run |
| `Heard(event)` | the egress role's program only |
| `Sweep` | anyone; actions-pods books its own a whole egress wait (`DEFAULT_WAIT`) out while a check waits on a run no machine started |
| `SetConcurrent { most }` | the validators' vote, or an account holding the name `actions-pods` in the programs role (`programs::Query::Owner`) |
| `Register` | anyone; it reads the labels from this program's params in the programs role, never from its sender |

A Set of this program drops the frames its old code had parked on its runs' waits, but each wait
keeps streaming to the new code: the machine sends an alive event every `every` seconds, and each
event moves egress's expiry a whole wait on. A held run's row (`Query::Pods`) names the code that
waits on it, so the first event of its wait that reaches other code, a beat or the run's end,
books that check's `Resume` the block after. The `Resume` waits on the run again and finishes the
check. No `Sweep` is needed after a Set. An event of a wait whose run this runner no longer holds
is dropped, and a run let go takes any end its waits left with it, so a later run of the same
name never reads it.

`SetConcurrent { most }` sets how many runs this runner holds at once (unset: 1; 0 is refused). A
check offered past it waits until one of this runner's runs ends. Placement among machines is
resources' own: each machine offers a capacity, and egress waits for a placement before it
carries the request.

Waiting checks take free room oldest first, ordered by the actions queued height and check id.
Whenever room frees, the waiting checks run again the block after. Room frees when a run ends, when
a claim is refused, when a run start errs the check, or when a sweep stops the run of a check that
no longer runs.

A run no machine started (a 5xx answer, or egress not carrying the request: the request expired
unanswered or no node serves the service) keeps the check queued and books a `Sweep` a whole
egress wait out, which asks again. Any other refusal errs the check.

Every query is answered for anyone.

## What a check runs

`POST /v1/runs` names the job's `image` as the run's toolchain (a folder the machine holds; an
empty image names none), `sh -c` over the job's steps with `set -e`, the job's env, the repository
at the check's commit at `$WORK/<repo>`, each job input, and each output of a job it needs at
`$WORK/needs/<job>/<path>` (`$NEEDS` names that folder), and a `label`, `check <id>
<repo>/<workflow>/<job>`, which the machine keeps on the run's card for Compute. The machine sets `$WORK`, `$OUT`,
`$TMPDIR`, `$HOME` and `$CACHE` itself. A job's `cpu`, `memory` and `scratch` asks are not the
machine's to honor: a run writes only its own folders.

## Where a check's log goes

The machine writes a run's log, and its `$OUT` files as blobs, when the run ends: the log into
files at `/home/<this program's id>/checks/<repo>/<commit>/<workflow>/<job>-<attempt>/log`, the
runner's own home on any network with files, and the report names that path. The machine writes
it as its own account: a write list set on that home that leaves the machines' accounts out
refuses the write, and the run's end then says the log was not kept. Every file in `$OUT` is put
as a blob of kind `output`, and its end names each with its path and size, which this runner
records with actions `Outputs`.

A check whose run this runner holds when it stops running some other way (superseded by a push or
a rerun, or reported by anyone else) has its run stopped (`DELETE /v1/runs/<name>`). Each run is asked with `hold: true`, so its
machine keeps its end until that `DELETE`, and a wait cut short still reads it; the machine
still keeps its log at that path, and a check superseded by a rerun is reported with it.

## How far a running check got

Each alive beat of a run's wait carries its log's size in bytes and last line, or why the machine
could not read them. Each such beat is kept as the check's `Query::Progress`, with the block height
and time it was heard, until the check ends. A beat comes every `every` seconds (half an egress
wait), so a read time that stops moving while the check still runs says its wait is lost, and a
run that is gone ends the check. An event's `data:` field reads with or without the space after
its colon, as Server-Sent Events allow.

## A check past its time limit

A check whose job states `timeout-minutes` (actions `Query::TimeLimit`) is timed by block time from
its claim. Whenever an event of its run's wait other than the run's end arrives (an alive beat
included), and whenever a wait on its run ends and the run still runs, a check that has run that
long has its run stopped; the stop answers the log's last lines (the last 80 lines, at most 2048
bytes, the tail Kubernetes' own `FallbackToLogsOnError` keeps), and the check is reported failed,
its summary saying how long it ran, the limit, and those lines. Beats keep the wait open, so the
beat after the limit ends the check: it ends at most one beat (`every` seconds, half an egress
wait) past its limit, or one egress wait (`DEFAULT_WAIT`) where the beats stop. One frame finishes
a check: whichever of the beat and the waiting frame reaches the end first stops the run and
reports, and the other leaves the check alone. A run taken up after an update of this program that
recorded no claim time is timed from when it is taken up. A job that states no limit runs until
its run ends.
