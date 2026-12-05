# actions

Checks for forge repositories: each matching workflow file at a pushed, dispatched or explicitly triggered
commit starts a run, whose jobs are queued as checks and offered to the
runners whose labels cover them; each check's state reaches forge as its
commit's status. Shapes: `src/lib.rs`; checks: `src/rules.rs`.

## Who may call each op

| Op | Who may call it |
|---|---|
| `Watched(event)` | forge only (its watch deliveries) |
| `Trigger { repo, commit }` | any account; it runs every workflow at the commit but those whose `on.trigger` is false |
| `Register { labels, deliver }` | any account, for its own runner row; a program that registers is offered checks |
| `Claim { check }` | any account, while the check is queued; only the accounts its job's `runners` names, when it names any |
| `Report { check, state, summary, log }` | the account that claimed the check, while it is running; any account while it is queued, to end it errored or superseded (as claiming it first would let it), or only those `runners` names |
| `Rerun { check }` | any account, once the check is neither queued nor waiting |
| `Preview { repo, n }` | retired; always refuses |
| `Outputs { check, files }` | the account that claimed the check, while it is running; who sent them is kept |
| `ReleaseOldOutputs` | any account; sent once after the runs started before outputs were held per run have ended, it lets go of every line held per lane (prefix `o`), and of nothing after that |
| `Migrate { limit }` | any account; it deletes up to `limit` of the time-limit rows (prefix `time_limits/`) kept for checks before workflows stopped stating `timeout-minutes`, and answers how many it deleted, 0 once none is left |

Every query is answered for anyone.

## What a job asks of its runner

A job's `cpu`, `memory` and `scratch` keys are kept as written and answered by `Query::Asks`
for every attempt of its check. actions reads none of them: what they mean is the runner's
(actions-pods honors none of them: a compute run has its machine's CPU and memory).

No check has a time limit: it ends when its runner reports it passed, failed or errored, or a
later attempt supersedes it. A job takes no `timeout-minutes`: a workflow stating one is an errored
run, as one stating any key a job does not take is.

## What it tells chat

A check of a push or dispatch run that ends failed or errored, in a workflow whose file names
`notify.channel`, is one notice (conversations' `Notify`) in that chat channel's conversation, message id
`actions-check-<check>`: kind `check`, group `check <check>`, subject
`<workflow> on <repo> <branch>` (a dispatch: `<workflow> on <repo> dispatch <event type>`),
status Failed, detail `<failed|errored> at <commit>: check <check> (job <job>, attempt <n>).
<summary>`, link the check's log (a whole link as it is, a files path as `files/<path>` on the
reader's chain), and concerns the account that pushed or dispatched, so only they are told.
A push to a branch forge-chat's rules map to a room open to post (its `BranchRoom`) is told in
that room instead, unless forge-chat tells the check's status there itself (its `StatusRoom` for
the commit and actions' own account: a mirrored change's commit, with actions among its
reporters), so it is told once.
Such a run that errs before it queues any check (a dispatch payload that is not text) is the
same notice as `actions-run-<run>`, group `run <run>`, detail
`errored at <commit>: run <run>, before it queued a check. <why>`, with no link. A workflow file
that does not parse (jobs that need each other in a loop among them) names no channel, so its errored run tells nobody; its errored forge status
is what says so. A channel that refuses a notice leaves the report standing.

## Exact-source execution

Opening a change runs the workflows whose `on.change` names "opened" at the change's source head,
and each move of that head runs those naming "updated" at the new head, superseding the change's
earlier runs as a push supersedes its branch's.
`Trigger` names an exact source commit to test by hand; no synthetic merge commit is created.
Results belong to that commit and never prove another source or target pair.
Push and dispatch workflows still run on their event's exact commit.
The legacy `Preview` operation always refuses.

## Merge runs

When forge stages a change's merge commit (its `Staged` event: the squash of the front change of
a target's merge line, built on the target's head), actions runs every workflow whose `on.merge`
is true at that commit, as the event `Preview { n }`, superseding the change's earlier merge runs.
Once every one of that commit's merge runs has ended, actions reports one status `merge` on it,
once: `Passed` when every check passed, `Failed` when one did not, `Errored` when a workflow did
not parse, and `Passed` at once when the commit has no merge workflow. A repository that requires
`merge` from actions lands the commit on `Passed` and takes the change out otherwise. When the
change leaves its line (`Left`), its merge runs still going end superseded.

## Repository overview

CI on forge.
`actions` watches pushes, dispatches and changes opened or moved, reads `.forge/workflows/*.toml` at that exact commit and starts matching workflows (`on.push` branches, where a name ending in `*` takes every branch that starts with what comes before it, `on.change` events, `on.dispatch` event types, and `on.merge` for a merge line's staged commit).
Manual `Trigger` reads the named commit.
Each dispatched job receives its payload as `DISPATCH_PAYLOAD`.
`on.trigger` (false: `Trigger` passes the file over), `on.supersede` ("unstarted" or
"never", below), `[notify] channel`, `[[jobs]]` with `id`, `runs-on`, `image` (what the job runs in, as
its runner reads it: for actions-pods the name of a toolchain the compute machine holds;
none for a runner that is its own environment), `steps`, `env`, `inputs`,
`needs`: the jobs of the file that must pass first, where a need that names no job, the
job itself or a loop makes the run errored, and `runners`: the accounts whose claim and
report count for the job, offered to no other runner and claimed, reported and given
outputs by no other account; a job that names none is any runner's, and an empty list
makes the run errored) and queues one check per job (waiting while a job it needs has
not passed, queued, running, passed, failed, errored, superseded, or skipped when a job
it needs ended otherwise, and so on down what waits on it; each is its commit's forge
`Status` in `<workflow>#<job>`, waiting as pending and skipped as errored), offered to
the program runners whose labels cover `runs-on` (a program runner that refuses its
offer ends the check errored, saying why; an account registers as a runner too: it hears
no offer, finds its checks in `Queued`, and claims and reports them with its own key, as
eddy-claude does for `claude`); a runner claims it, and the account that claimed it
reports it and records its outputs while it runs (one whose claim was refused reports it
errored), anyone reruns it (a rerun is numbered one past the newest attempt of its job in the run,
so two reruns of one check never share an attempt; it waits again on the newest attempt of each job it
needs, and an attempt that passes brings back, as its next attempt, each job of the run
its failure had skipped); a runner records what a running check produced with `Outputs`
(files by blob id, read back with `Query::Outputs`; actions holds each on a line of its
run, job and path, refusing one no node can read; the next attempt of that job in the run
takes the line over, and once a run of the same repo, workflow and event ends with every
job's newest attempt passed, each ended run older than it lets go of its lines, so once a
putter ends its upload custody a lane keeps the outputs of its newest passed run, of the
runs that ended after it and of the runs still going), and `Query::Needs` names, for each
job a check needs, the passed check that met it, so a runner places a check's inputs
from the network alone; and a red check of a push or a dispatch, or such a run that errs
before it queues a check, is told in the workflow's channel, or a push's in the room forge-chat's rules give its branch
(a workflow file that does
not parse names none). `Runs { repo, event, page }` lists a repository's runs of one
event, oldest first: a branch's pushes (`Push`), a change's merge runs (`Preview`) or the
runs triggered by hand (`Manual`); runs recorded before actions kept that index are not
listed. A check still queued or running ends superseded, posting nothing, when the next
push to its branch or the next dispatch of its event type starts; forge hears it as errored. A workflow with
`on.supersede = "unstarted"` gives way on its line only while no runner has claimed a
check of its run: a run a runner took goes on to its end, its waiting and queued jobs
included. One with `on.supersede = "never"` never gives way: each of its runs goes on to
its end, however many newer runs start on its line. A dispatch starts no jobs in a workflow whose run at the same commit, of the
same event type and payload, still answers it (each job's newest attempt passed, or is
waiting, queued or running in a run that went on): its run is recorded with `error`
naming the run that answers it, and nothing is told or reported to forge. `Trigger { repo, commit }` runs every workflow at a commit but those with
`on.trigger = false`. `actions-pods` is a runner: it books each offer and claims it in
its own run the block after, so how deep the offer arrived never matters; it runs a
claimed check as a run of a compute machine through egress, hears it end on the run's
`wait` stream (the machine keeps its `log` in files at
`/home/<its program id>/checks/<repo>/<commit>/<workflow>/<job>-<attempt>/log`, the
runner's own home, which the report links and which is all that folder holds, and puts
every file of `$OUT` as a blob of kind `output`, which the runner records as the check's
outputs, found with actions `Query::Outputs`; a run that passed but whose log and out were
not kept, or whose outputs were not recorded, errs its check, since a job that needs it
would find nothing), places what the jobs a check needs
produced at `$NEEDS/<job>/<path>` as blob inputs of its one run (every runner exports
`OUT` and `NEEDS` naming its outputs and needs folders, so a workflow's steps write
`"$OUT/…"` and read `"$NEEDS/<job>/…"` whatever runner claims them) (an output path that
would leave that folder errs the check), reports and lets the run go; before it counts
the runs it holds, it stops those of checks that ended (a superseded one among them); a
run no machine started (a 5xx, or egress not carrying the request) leaves the check
queued, never errored, tried again when one of its runs ends or at a `Sweep`, and while
such a check waits it books itself a `Sweep` a whole egress wait (`DEFAULT_WAIT`) out; a
4xx still errs the check at once; `Waiting` lists only the checks still queued, so one that
ended elsewhere is not counted before its retry drops it; waiting checks take free room
oldest first.
