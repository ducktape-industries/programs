# actions-pods

An actions runner that runs each check it is offered in a pod of the pods
service, which it reaches through egress, and reports how the pod ended.
It calls egress's `pods-builds`, a service routed like `pods` whose route
needs the offer label `builds`, so a check runs only on a provider that
offers builds. It makes each pod with `"hold": true`, so the pods service
leaves the pod to it after the run ends, while it reads `/out` and before
it deletes the pod.
Shapes: `src/lib.rs`; checks: `src/rules.rs`.

## Who may call each op

| Op | Who may call it |
|---|---|
| `Offer(offer)` | actions only |
| `Run { check }`, `Resume { check }` | actions-pods' own scheduled run |
| `Heard(event)` | the egress role's program only |
| `Sweep` | anyone; actions-pods books its own a whole egress wait (`DEFAULT_WAIT`) out while a check waits on a pod the cluster did not make or the quota had no room for |
| `SetConcurrent { most }` | the validators' vote, or an account holding the name `actions-pods` in the programs role (`programs::Query::Owner`) |

A Set of this program drops the runs its old code had parked on its pods' waits, but each wait keeps
streaming to the new code: the pods service sends an alive event every `every` seconds, and each
event moves egress's expiry a whole wait on. A held pod's row (`Query::Pods`) names the code that
waits on it, so the first event of its wait that reaches other code, a beat or the pod's end,
books that check's `Resume` the block after. The `Resume` waits on the pod again and finishes the
check. No `Sweep` is needed after a Set. An event of a wait whose pod this runner no longer holds
is dropped, and a pod let go takes any end its waits left with it, so a later pod of the same
name never reads it.

`SetConcurrent { most }` sets how many pods this runner holds at once (unset: 1; 0 is refused). A check offered past it waits, as one the quota had no room for does, until one of this runner's pods ends.

Waiting checks take free room oldest first, ordered by the actions queued height and check id. A later check never overtakes an older check waiting for quota, even when another concurrency slot is free. Whenever room frees, the waiting checks run again the block after. Room frees when a pod ends, when a claim is refused, when a pod creation errs the check, or when a sweep deletes the pod of a check that no longer runs.

A check whose pod the quota has no room for (the pods service answers 403 `exceeded quota`) keeps its place ahead of later checks. Its turn is retried when room changes for this runner (one of its pods ends, a sweep, `SetConcurrent`). Room the quota lacks also frees when another pod of the namespace ends, which this runner never hears, so the refusal books a `Sweep` a whole egress wait out. A later smaller check does not bypass it.

Every query is answered for anyone.

## Where a check's log goes

A check's `/out/log` is copied into files at
`/home/<this program's id>/checks/<repo>/<commit>/<workflow>/<job>-<attempt>/log`, the
runner's own home on any network with files, and the report names that path. The pods service
writes it, as its own account, through `/v1/pods/<pod>/file`: a write list set on that home that
leaves the pods service out refuses the copy, and the check's summary then says the log was not
kept. Every other file in `/out` is put as a blob of kind `output` and recorded with actions
`Outputs`.

A check whose pod this runner holds when it stops running some other way (superseded by a push
or a rerun, or reported by anyone else) has its `/out` kept the same way before its pod is
deleted, so the log of how far it got is at that path too; a check superseded by a rerun is
reported with it. A check superseded before it ever had a pod has no log.

## How far a running check got

The wait on a check's pod names its log, `/out/log`, in the wait's `log` header, so each alive beat
the pods service sends while the pod runs carries the log's size in bytes and its last line (from
the log's last 2048 bytes), or why the service could not read them. Each such beat is kept as the
check's `Query::Progress`, with the block height and time it was heard, until the check ends. A
beat comes every `every` seconds (half an egress wait), so a read time that stops moving while the
check still runs says its wait is lost, and a pod that is gone ends the check. A beat that names no
log, from a pods service that reads none, leaves the last read as it was. An event's `data:` field
reads with or without the space after its colon, as Server-Sent Events allow. A header carries the log,
not a query word, because a pods service that reads no log ignores a header it doesn't know and
refuses a word.

## What a job asks

A check's `Asks` supply scratch paths to its Pod.
CPU and memory asks do not become Pod resource requests or limits and do not constrain Cargo concurrency.
User-provided job environment remains unchanged.


## A check past its time limit

A check whose job states `timeout-minutes` (actions `Query::TimeLimit`) is timed by block time from
its claim. Whenever an event of its pod's wait other than the pod's end arrives (an alive beat
included), and whenever a wait on its pod ends and the pod still runs, a check that has run that long
has the last lines of its `/out/log` read (the tail Kubernetes' own `FallbackToLogsOnError`
keeps: the last 80 lines, at most 2048 bytes), its `/out` kept as for any end, and its pod
deleted, and it is reported failed, its summary saying how long it ran, the limit, and those lines.
Beats keep the wait open, so the beat after the limit ends the check: it ends at most one beat
(`every` seconds, half an egress wait) past its limit, or one egress wait (`DEFAULT_WAIT`) where the
beats stop. One run finishes a check: whichever of the beat and the waiting run reaches the end
first copies, reports and deletes, and the other leaves the check alone. A pod taken up after an update
of this program that recorded no claim time is timed from when it is taken up. A job that states no
limit runs until its pod ends.
