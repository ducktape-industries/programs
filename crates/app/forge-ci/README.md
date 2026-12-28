# forge-ci

forge-ci runs the checks of forge repositories. Each file of a repository's `.forge/workflows/`
starts on the events it names, each of its jobs is one check, and each check is reported to forge as
the commit's status `<file>#<job>` of forge-ci's own account. It runs nothing in a repository until
someone who may change the repository's settings turns it on there, so a mirror runs none of its
source's jobs.

forge-ci, forge and whoever runs the checks know each other by contract alone:

- **forge** tells the program in the role `ci` what happened (`Happened`, its `Watched` events) and
  takes statuses. Which statuses a merge requires, and what a merge line does with them, is forge's.
- **forge-ci** decides what an event starts and ends, keeps each run and check as one row, and is
  the one place that says why a check ended.
- **a runner** takes a check and says how it ended, by `forge_ci_contract::runner`: the program
  forge-ci's params name (`Params::runner`; a founding names compute), or an account a job names.

Shapes: `contract/`. Code, in reading order:

- `events.rs`: what forge tells, booked in its write and acted on a block later
- `enrolment.rs`: which repositories forge-ci acts in; `forge.rs`: what it reads of forge
- `workflow.rs`: a workflow file; `runs.rs` starts one, `lines.rs` says when an older one gives way,
  `checks.rs` is each job's life
- `announced.rs`: a check's end at its own address, and what ends a wait there
- `asks.rs`: the call that made something happen, and its end once every check it started ended
- `offers.rs`: a check handed to its runner and back; `keeps.rs`: the outputs it holds
- `red.rs`: who is told of a red push; `state.rs`: the rows; `queries.rs`: its answers

## Arriving on a network

As forge-ci begins (`init`) it books one ask of forge for the next block (`LetChecksGo`), because on
a network that is updated forge-ci begins beside the forge of before, whose code is replaced later
in the same block. forge then tells forge-ci of each staged squash that waits for its word, so no
merge line goes on waiting for a check forge began itself, and lets go of the checks it ran before
there was a ci: each still pending ends, and what forge kept of them goes. Whatever program takes
the role later asks the same as it arrives. Nothing is turned on by that. A repository whose
workflows forge ran starts none until someone turns them on here, since forge ran the files of a
mirror just the same, and a merge that waits for a check is let go with the words that say what to
do.

## Turning it on

`Enroll { repo, change }` and `Withdraw { repo }` answer to forge's `Admits { repo, account, right:
Settings }`, the rule forge judges a change of the repository's settings by. Turning on starts
nothing by itself, but for the open change it names: that one's head starts what its opening would
have, and the answer is how many runs that made. Where it is on already, a second `Enroll` starts
nothing and whoever turned it on stays named. Turning on is refused while a workflow file at the
default branch's newest commit does not read, naming the file and why: nothing in it would run, and
whoever turns it on is there to mend it. Turning off ends every check still going there, and
stops only what starts: where a change closes, merges or leaves its line after that, forge-ci still
ends what it ran for it and lets go of the outputs it held. `Enrolled { repo }` and `Repos` say
where it is on.

Workflow files that ran nothing are never silent. `Unstarted { repo, change }` says why a change that
holds some has no checks, and forge's view says so where they would be, with the button that ends it:

- `Off`: nobody turned the repository on here. `Enroll` with the change turns it on and starts them.
- `Missed`: it is on, and none ran at the change's head, because forge-ci refused the news of it,
  came later, or was off then. `Start { repo, change }` starts them, for whoever may push. A status
  of a workflow file at that head says it ran, whoever ran it, unless all of them gave way; and
  while the step forge-ci booked for that commit is still to come, nothing is missed.

Whoever pushes straight to a branch, with no change open, reads `Off` nowhere, because forge shows a
commit's checks on a change alone. A reader finds forge-ci by
the role `ci` it fills, so a network that runs no forge-ci shows nothing, and one that runs another
program in that role shows what that one answers.

## A fault here never reaches a push

forge tells forge-ci in the op that moved the ref, by one call at that op's end (`Happened`, all its
events) whose refusal undoes nothing of forge's. forge-ci does two things there: it checks that the
repository is turned on and books its own step for each event for the next block (`ActFor`, `Act`
where no call waits for the end), so a push pays for no more. In that block the step calls `Make`,
which starts and ends runs. Where `Make` is refused, everything it wrote is undone and the step
writes a run whose `error` says why, with an `Errored` status on the commit. Where the step itself is
refused whole, `NotActed` says so to the call that waits. A status forge does not take, and a notice
a conversation does not take, undo nothing.

Where `Happened` itself is refused, by a fault of forge-ci or because forge-ci could not book its
step, forge-ci can write nothing, so forge says it (`forge/src/ci.rs`): an `Errored` status of its own
on the commit, with the refusal in its context, and the change whose squash it was leaves its merge
line with the same words once it is the front.

`Heard`, one event in a message, is how a forge from before `Happened` tells it, and does the same.

## Whoever set checks going hears their end

A push, an opened change, a dispatch, a `Trigger`, a `Rerun`, a `Start` or an `Enroll` with a change
answers at once, and its end comes later (awaits' README): once every run it started is over, in one
sentence that counts its checks and names each that failed, or says that none ran because no `.toml`
file in `.forge/workflows` starts on it. Where the runner says that nobody there takes a check
(`Untaken`, below), the end is that they wait, for what, and that they run by themselves once it is
there: a network starts with no computer offered, and an end that waited for one might never come. It
is Failed where one failed and Withdrawn where none did and something newer replaced one, or somebody
stopped it. forge holds the call it makes here for whoever called it, so an agent that pushed hears
its checks end as the end of its own push.
A push that starts nothing ends with its answer, and a trigger or a check run again that finds its
run still going ends with that run.

`asks.rs` keeps one numbered ask for each such call: the events not acted on yet and the runs not
over yet. What a person signs has no call to end, so nothing is kept for it.

Two events forge-ci refuses on purpose in a repository that is not turned on, with who turns it on:
a dispatch, whose sender would otherwise take silence for a run, and a squash staged (`Staged`)
where statuses of forge-ci are required, whose change would otherwise wait for a status nobody
sends. Where forge-ci is turned off after it took a squash and before it acted on it, each status
the line waits for is `Errored`, and the run says the same words.

## A workflow file

TOML, such as this `.forge/workflows/tests.toml`, which runs a repository's tests on each change and
on each push to `main`:

```toml
name = "tests"

[on]
change = ["opened", "updated"]
push = ["main"]

[[jobs]]
id = "unit"
steps = ["python3 -m unittest"]
```

Its one check is the status `tests.toml#unit`. The file is read where it is committed: on a push, at
the pushed commit; on a change, as the merge would leave it, so a file on `main` runs for each change
into `main`. It starts nothing until the repository is turned on (`Enroll`), and its checks then
wait, queued, until a computer of the network offers to run them. So before you tell a person that
their tests run, ask whether one does (compute's `Offers`, where compute runs them). Where none does,
tell them that nothing tests their code until somebody's computer offers, and that a required check
holds every merge until then. `Enroll` says it only where it starts a change's checks, and only to
whoever sent it: not to you where a person signed it.

To let nothing into a branch while the check fails, forge's `RequireStatus { repo, context:
"tests.toml#unit", reporter, required: true }` names it, `reporter` being forge-ci's account, which
identity's `OfProgram` answers. From then on a change lands by forge's `MergeAsk`, once the check
passed on the commit the merge makes, and no push moves the repository's head branch or a protected
one (`Protect`).

`name`, `on`, `notify` and `[[jobs]]`. Any other key makes the file a run with an error and no check:
the commit's status `<file>` is `Errored`, and `Runs` of the event answers why.

| `on` | starts the file |
|---|---|
| `push` | a push or merge moved a branch it names; a trailing `*` takes every branch that starts so |
| `change` | a change `opened` or `updated` (a new head) |
| `dispatch` | a `Dispatch` of forge's with an event type it names |
| `trigger` | `Trigger { repo, commit }`; true unless set false |
| `supersede` | `"latest"`: a push or dispatch of the file ends its older runs at once, even started ones. `"waiting"`: it waits for the one that goes to end, so one run of the file goes at a time (see Runs). Any other text is the default |
| `awaited` | true where someone waits on what a push of the file makes, as the readers of a release each push builds do: its checks go with those of a change. Unless set, a push's checks go behind them all |
| `stands` | true where what the file says at a change's head stands for its squash, so the merge line does not run it again (see Runs). For what a merge hardly ever breaks, such as a linter: name the target in `push` as well, and what one does break is told in the change that landed it |

A push, a dispatch and a trigger read the files at the run's commit. A change's run (`Opened`,
`Updated`) reads them as merging the change into its target would leave them, so its steps may be
ones its commit never held. Whoever trusts a run by its commit, as core's signer does, takes only the
first three; an event added later says here which it is.

`notify` is a conversation, `{program, kind, id}`: a red push or dispatch of the file is told there.

| A job's key | |
|---|---|
| `id`, `steps` | its name, and shell lines run in order in one shell that starts at the root of the repository's checkout and stops at the first that fails |
| `runs-on` | the labels its machine must have, each one a machine on this network offers (compute's `Offers`); left out or empty, any machine; `pods`, which named the runner before compute, asks for none |
| `image` | the toolchain, by the name its runner offers it under; left out, the machine's own tools |
| `env` | variables; a dispatch adds its payload as `DISPATCH_PAYLOAD`, and a payload that is not UTF-8 text is a run with an error |
| `inputs` | `{path, files}`, a file of files, or `{path, forge: {repo, rev}}`, a commit of a forge repository, one commit deep; `rev` is a branch, a full ref or a commit id, read as the run goes (see Runs) |
| `needs` | jobs of this file that must pass first, whose outputs are placed for it |
| `runners` | the accounts that may take it; left out, the program forge-ci's params name |
| `outputs` | the kind its outputs are kept as blobs of, such as `program` for code a Set can name |
| `keep` | `"blobs"` (the default), or `"files"`: under `out/` beside the check's log, so no job can need it |

## Runs

An event starts one run per file that names it, and a run reads everything once, as it starts: its
jobs, their inputs' commits, the branch its commit is read against, its cache line. One that has to
wait (`supersede = "waiting"`, or a squash that waits for its head's checks) reads its inputs' commits
as its turn comes, so what landed in them meanwhile is in it. Its own commit stays the one it was
started for. An input that cannot be read by then ends the run there: its `error` says which one and
why, as it does where one cannot be read at the start, and its checks end `Skipped` with the same words.

A change's run reads its files as a merge would leave them (forge's `Folder` with `into`), so a
branch cut before its target dropped a job does not run it. A file both sides changed that does not
merge is a run with an error. What the target drops later goes with the change's next head.

A run stands on a line: a branch, a dispatch's event type, a change, or a change's merge line. When
something newer happens on that line, one rule says what an older run does (`src/lines.rs`):

- It gives way at once, and what it still runs ends `Superseded`.
- The one exception is a run of a push or a dispatch that has started, which is once a runner claimed
  one of its checks: it goes on, until a newer run of its file passes whole. `supersede = "latest"`
  takes the exception away, for the file's older runs too.
- `supersede = "waiting"` keeps the exception and makes a newer run of the file wait for it: it is
  made at once, and its checks stand `Waiting` until every run of the file on that line that goes
  before it has ended, passed or not. The next event replaces it, so what goes next is always the
  newest. A push's run goes from the moment its checks are handed to runners, claimed or not: were
  it replaced while it stands in a runner's queue, each landing would send the file to the back of
  that queue, and where landings come faster than places nothing of it would ever run. A dispatch's
  run goes once it started: whoever dispatches again before that names the commit wanted instead.
  That suits a file that is long and whose newest answer is the one that counts, such as a release
  build or a whole suite. A run whose machine is gone, before it claimed the check or after, holds
  the next one until the check is run again: that takes the attempt back and offers a new one to
  whoever its job names, and where that is a program it goes to another machine, or ends at once
  where none can take it. Only `Rerun` starts a run of the file beside another:
  whoever runs a check of an ended run again gets it at once, though the next one went meanwhile, and
  a run made after that waits for both. A run that left the line, or stands on none, holds nothing.
- A run already doing what the event asks (the same commit, file, jobs, payload and input commits,
  still going or passed) stands for the newer one, and no other starts. One that still waits does so
  wherever its inputs have moved, since it reads them later than the event. A dispatch still gets a run
  of its own, which starts nothing and says which one answers it.

The line ends with its change, and every run on it gives way. One that gave way is not run again,
but for those the exception covers. A trigger stands on no line, so nothing newer ends its run. A second
one at the same commit starts no other run of a file whose triggered run still goes.

A merge line may have several of its changes tested at once, each on the last squash in front of it
that has not failed. Each change has its own line here, so they run side by side, and a squash built
again ends the run of the one it replaces and no other. A squash forge no longer tests (its
`MergeTested`) starts nothing. A squash runs only the jobs the repository requires of forge-ci's
account, and what they need. A required file or job that is not there reports `Errored` on its
context, so the line takes the change out.

A file that says `stands` is not run again at a squash where the newest run of it at the change's head
has every job the squash asks for, each word for word the same: its steps, its machine, its toolchain and
its inputs at the same commits. What that run says is the squash's: its checks end `Passed` or `Failed`
as the head's did, with the log of the head's, and leave no outputs. Where the head's still go, the
squash's stand `Waiting` until all of them passed or one failed, and those of the head's no runner has
come to are offered again as the line's own (`first`), so a change asked to merge as soon as it is approved
is linted once and does not stand behind the lints of changes nobody merges yet. One that failed ends the
squash's at once, those that have no word of their own `Skipped`, so the line goes on without the change.
The squash's jobs run like any other where the head's never said: no such run, none failed and one was
stopped or ended `Errored`, or steps that `main` changed since. A file without `stands`, such as a test suite that two changes break only together,
runs on each squash.

`Trigger`, `Rerun`, `Start` and `Stop` are for whoever may push (forge's `Admits … Push`). `Trigger` is
refused at the squash a merge line is checking: its own checks decide it. `Start` is refused for a
change that is merged or closed or whose branch is gone, which has no head to check.

`Stop { run }` ends what a run still has going, `Superseded` with who stopped it, so a release held on
purpose reads as stopped and not as broken. The run stays on its line: a run of its file that waited
for it goes, and `Rerun` of its first check starts it again. A merge line's run is refused, because
the line waits for its checks: forge's `MergeLeave` takes the change out and ends them.

## A check

`Waiting` until its run may go (see Runs; its summary says so) and every job it needs passed (`Skipped`
once one ended otherwise, or where its run cannot go), then `Queued` until a runner claims it, `Running`, and `Passed`, `Failed`, `Errored` (its runner broke, not the code) or
`Superseded`. On a network where no computer offers compute a check stays `Queued`, and starts once
one does: compute's guide says how to add it (`## Attach a computer`), and its query `Offers` lists
those there are. forge is told `Pending` as it is queued and how it ended, with its log. Two runs of
one file may stand at one commit, a push's and a dispatch's, and share its statuses. The newest check of
a context there that did not give way owns that status. However a check ends, forge is told the owner's
state, or nothing where the owner is a newer check, which said its own. So a run that another line
replaced hides none that still goes or has ended, and an older run never speaks over a newer one.

Running a check again is a new attempt, and the jobs of its run that need it, skipped or ended with a
run somebody stopped, are `Waiting` again from that moment, unless another of their needs ended
otherwise than passed: while a need goes, nothing after it reads red. In a run a newer one replaced
they stay as they ended, so a check run again there publishes nothing old by itself.
A check run again keeps the input commits its run read, so all jobs of a run build from the same ones.
Only where no runner ever claimed a check of the run and none of them still goes, such as one stopped
while it waited, does `Rerun` read them anew, and it is refused where one cannot be read.
`Rerun` of a check whose newer attempt still goes starts no other, so two people who press it on one
failure get one attempt; `Rerun` of that attempt takes it back and offers a new one.

### Announced

Each check is announced at the subscriptions role at its own address,
`@ducktape-industries/forge-ci/check/<n>`, in the words of what was asked for
(`crates/app/subscriptions/README.md`), by no account and with its `State` as the event:

| Kind | The check is | Settles |
|---|---|---|
| `asked` | made, `Queued` or `Waiting` for another job or run | no |
| `started` | `Running`: a runner claimed it | no |
| `ended` | `Passed` or `Failed` | yes, closed |
| `errored` | `Errored` | yes, closed |
| `withdrawn` | `Superseded` or `Skipped`, or its repository was turned off | yes, closed |

Every ending passes one place (`checks::close`). forge announces the commit's status of the same job at
its own address and asks whoever a red one concerns to look, so this one asks nobody. `LinkEnds { paths,
page }` answers for that address what ends a wait there, the link_ends contract (`store::ends`): `Comes`
while the check goes, and `Came`, with how it ended, once it has. Every other path answers null.

## Runners

An offer (`runner::CheckOffer`) is a check whole, so a runner needs to ask forge-ci nothing else.
Beside the check's number and what it is of (`repo`, `commit`, `workflow`, `job`, `attempt`), it
holds:

| An offer's field | |
|---|---|
| `runs_on` | the labels the machine it runs on must have |
| `toolchain` | the toolchain its steps need, by the name the runner offers it under |
| `inputs` | what is placed at each `path` of the work tree before the steps run: a forge commit with `depth` commits of history and, `beside` it, the branch it is read against, a file of files, or a blob |
| `folder` | the folder of the work tree its steps start in |
| `steps` | shell lines, run in order in one shell that stops at the first that fails; `OUT` names the folder of what it leaves, `NEEDS` the work tree's `needs` |
| `env` | its variables |
| `keep` | the files folder its log goes in, as `log` |
| `outputs` | where what it leaves in `OUT` goes: files under `keep`'s `out`, named in no report, or a blob each, of this kind, named in its report |
| `cache` | the line of build state it starts from, and whether a pass writes it |
| `ahead` | whether someone waits on it: a merge line, whoever is to merge the change it checks, whoever asked for its run by a dispatch or a trigger, or, for a push, those its file says do (`awaited`). It goes before any other push's check, which nothing waits on; a rerun is its run's again |
| `first` | whether a merge line waits on it, and with it every change behind: a squash's check, or one at a change's head whose word its squash waits for. It goes before the other checks that are `ahead` |

An offer, like each row forge-ci answers, stands in an `Open`, so it can gain a field at its end and
a runner built before still takes it. A runner passes such a field over, so what it must not pass
over is a new kind of `Asked` instead, which it refuses.

forge-ci puts an offer together once, in a frame of its own (`Hand`). One that cannot be put
together ends its check `Errored`, saying why, so what a runner finds in `Offered` can always be
read.

**A program** is named by forge-ci's params with the bytes put before each call (`deliver`).
forge-ci calls it with `deliver ++ borsh(Asked::Offered(offer))` and waits. The runner keeps that
call open while it has the check. It sends `Claim { check, at }` once, as a machine first has the
check, `at` where it runs as a `duck://` path (`@ducktape-industries/compute/run/1`), and `Report`
whatever ends it, no machine or a broken one too, then lets the call end. A runner that refuses the
call, or lets it end without a report, ends the check `Errored` with its words; one whose code
declares no op at `deliver` is older than this contract, and the check says to update it.
While nobody at all is there to take a check, or nobody there takes one like it, the runner says so
once with `Untaken { check, why }`: the check stays `Queued` with `why` as its summary, whoever asked
for it hears that it waits, and a `Claim` goes on as ever. A machine that is there and full is no such
case, and the runner says nothing of it.
`Asked::Withdrawn { check, at }` asks it to stop, `at` as the claim said and none where forge-ci has
heard no claim, and whatever it reports afterwards is refused.

A Set of forge-ci's code ends every call forge-ci holds open, and no check with it: one its runner
has goes on, and the runner's report ends it. That is why a report is owed for each check taken, not
only for one that ran.

Another runner takes compute's place by a Set of forge-ci's params: nothing in forge-ci names
compute.

**An account** a job names in `runners` reads its work with `Offered { account }`, each an offer whole,
takes one with `Claim` and answers with the same `Report`. Only the claimant reports a check; one it
never claimed it may end only `Errored` or `Superseded`.

A checkout is the repository at `<repo>/` at the check's commit, with the branch it is read against
beside it: a change's target, for its merge line's squash too, or a pushed branch's previous head. Each
side reaches down to the two commits' merge base and no further. What a squash was built on is its
parent, `HEAD^`: behind the front of a line that is the squash ahead, not the target's head. What the
jobs it needs left is at `needs/<job>/<path>`. Its log is kept under `/home/<forge-ci's id>/checks/<repo>/<commit>/<file>/<job>-<attempt>`.

A job's cache line is `<repo>/<file>/<job> <branch>`. A push to a protected branch (or the
repository's head), a dispatch or trigger of a commit one holds, and a merge line's squash into one
write that branch's line. Any other check only reads: its target's line, or the head's where its target is
no protected branch, whose line nobody writes, so a change made on top of another starts from what main built.

## What checks leave

forge-ci holds each blob a check reports until a newer run of the same file and event passes whole,
and what a squash's checks left until its change lands or closes. So what is to outlive a merge is
built by a push of the branch it lands on. Outputs that cannot be held make a pass `Errored`, saying
so. `Check` and `Checks` list the outputs the network still holds, so one let go of is listed no
more, and a job run again after what it needs was let go ends `Errored`, naming the check to run
first.

## Who hears of a red check

Whoever's call started it hears it as that call's end (above). Beside that:

A red check or run of a push, or a run that could not start, is told in the conversation of the
change whose merge made the commit on that branch (`src/red.rs`): one notice of kind `check` that
tags the change's author, so an agent that wrote it hears it as its turn. It names the commit, the
job, how the check ended and the commit that check last passed at on the branch, and links its log.
An older run may give way before it says anything, so what broke may be any change landed after that
last pass. A commit no change's merge made is told in no change, and neither is a dispatch. Where the
file names a `notify`, each red push or dispatch is told there too, to whoever pushed or dispatched,
tagging no one, so it hands no agent its turn.

## Who may call each op

| Op | Who |
|---|---|
| `Enroll`, `Withdraw` | an account that may change the repository's settings in forge |
| `Trigger`, `Rerun`, `Start`, `Stop` | an account that may push to the repository, where forge-ci is on |
| `Claim`, `Report`, `Untaken` | the accounts a check's job names, or the program it was offered to; once claimed, the claimant |
| `Heard`, `Happened` | the program in the forge role |
| `Act`, `ActFor`, `NotActed`, `Make`, `Hand` | forge-ci itself |

Queries answer anyone: `Checks { repo, commit }`, `Check`, `Run`, `Runs { repo, event }`, `Latest { repo,
event }`, `Offered`, `Offer`, `Enrolled`, `Repos`, `Unstarted`, `LinkEnds`. Lists come a page at a time,
oldest first, but for `Latest`, the same runs as `Runs` newest first.
