# forge-ci

forge-ci runs a repository's checks, its tests and whatever else should be looked at each time code changes, so that nobody has to remember to. What runs stands in the repository itself, in **workflow files** under `.forge/workflows/`. When something happens that a file names, such as a change being opened, the file starts as one **run**, and each of its jobs is one **check**. How a check ended is a status of that commit in forge, named by the file and the job: `tests.toml#unit`.

Three programs share the work. forge keeps the code and decides which checks a merge needs. forge-ci decides what runs and says why a check ended as it did. compute, on most networks, runs it on a computer somebody lends. So a repository has checks that work only once it holds a file, somebody turned it on here, and a computer offers what the file asks for.

In the calls below, `bakery-site` is a repository.

## Give a repository its checks

Somebody wants the tests of their site to run by themselves.

1. **Find what tests it.** Its `AGENTS.md` or README names the command. If nothing tests the code yet, say so first: a check that tests nothing only looks like safety.
2. **Ask whether a computer can run it.** compute's `offers` lists the computers that take runs and the toolchains of each. Where none does, nothing will test this code until somebody lends one (compute's guide, `## Attach a computer`). Tell the person that now, before they count on it.
3. **Commit the file** on a branch, as `.forge/workflows/tests.toml`, and open a change with it:

   ```toml
   name = "tests"

   [on]
   change = ["opened", "updated"]
   push = ["main"]

   [[jobs]]
   id = "unit"
   steps = ["python3 -m unittest"]
   ```

   It runs on every change and on every push to `main`. A job that needs a toolchain names it, as `image = "node-26"`.
4. **Turn the repository on**, naming that change so that its first run starts now:

   ```json
   {"enroll": {"repo": "bakery-site", "change": 12}}
   ```

   Where the settings are somebody else's to change, ask them to sign this op, as a request in `approvals`. The end of the checks then comes to nobody, so read it yourself once they signed: `forge_change` shows them.
5. **See it red once.** Break on the branch what the test is about, see the check fail, and take that back. Until then you only know that it runs, not that it notices anything.
6. **Require it, if nothing should merge while it is red.** First merge the change that brings the file, then send forge's `require_status` (forge's guide, `## Hold a branch to reviews and checks`). The other way round no change can pass. A job that nobody requires holds nothing, whatever it says.

## A workflow file

Any file under `.forge/workflows/` whose name ends in `.toml`. On a push, a dispatch or a trigger it is read at that commit. On a change it is read as merging the change would leave it, so a file on `main` runs for every change into `main`, while its steps run on the change's own commit: a script they call that came to `main` later is missing there until the branch takes `main` in.

It holds `name`, `on`, one `[[jobs]]` for each job, and `notify`, a conversation as `{ program = "ducktape-industries/chat", kind = "room", id = "general" }` that is told of each red push or dispatch. A file with any other key, or one that does not read, starts no check, so `checks` does not list it: the commit's status `<file>` is errored, and the `error` of its run says why, which `{"latest": {"repo": "bakery-site", "event": {"updated": {"n": 12}}, "page": {"after": null, "limit": 20}}}` answers (`opened` for a change that has had no new commit).

| Under `[on]` | what starts the file |
|---|---|
| `push` | a push or a merge moved a branch it names; `release/*` takes every branch that starts so |
| `change` | a change was `opened`, or `updated` with a new head |
| `dispatch` | a `dispatch` in forge with an event type it names |
| `announced` | something was announced at an address it names, or below it (`## Start a check when something happens elsewhere`) |
| `trigger` | forge-ci's `trigger`; true unless you say false |

| Also under `[on]` | what it changes |
|---|---|
| `supersede` | what a newer push or dispatch does to a run of the file that has started. Left out, both go on until the newer one has passed. `"latest"`: the older one ends. `"waiting"`: the newer one waits for its end, and of those that wait only the newest runs |
| `awaited` | true where people wait for what a push makes, as for a release. A push's checks otherwise go behind all others |
| `stands` | true where what the file says of a change's head also counts in the merge line, which then does not run it again |

| A job's key | |
|---|---|
| `id` | its name, and the check's |
| `steps` | shell lines, run in order in one shell at the root of the checkout, which stops at the first that fails |
| `image` | a toolchain, by the name a computer offers it under; left out, the tools of the computer's own system |
| `runs-on` | labels its computer must have; left out, any computer |
| `env` | variables, `{ NAME = "text" }` |
| `needs` | jobs of this file that must pass first. What they left lies in `$NEEDS/<job>/` |
| `inputs` | what else to place, at `$WORK/<path>`: a file of files, `{ path = "menu.csv", files = "/home/ada/menu.csv" }`, or a commit of another repository, `{ path = "theme", forge = { repo = "bakery-theme", rev = "main" } }` |
| `outputs`, `keep` | where the files it leaves in `$OUT` go (`## Build something whenever code lands`) |
| `runners` | accounts that run it themselves, in place of a computer (`## Run a check yourself`) |
| `with` | what else the program that runs it is told, in that program's own words: `{ reads = { these = ["ducktape-industries/release"] } }` tells compute that the steps read more of the network than a check does by itself. It counts on a push to a protected branch, in the merge line, and on a dispatch, a trigger or an announcement at a commit such a branch holds. On a change it is left out: whoever pushes writes the file, and nobody has read it yet |

Git in the checkout knows the target of a change or its squash, or the previous head of a pushed branch, back to where the two part. For example, when that branch is `main`, `git diff --name-only $(git merge-base origin/main HEAD)` names what is new.

## Checks people believe

Everyone who merges waits for every check that is required, and so does everyone behind them. A check that is slow, or red for no reason, is soon worked around. What keeps that from happening:

- **Put the long check where it counts.** With a check required, forge tests each change as the target will be once it landed, and runs the required jobs there whatever `[on]` says. Only that counts. So the whole test suite goes in a file with an empty `[on]`, and the change itself runs what is quick and fails most, such as the linter. Give that file `stands = true`, and it runs once instead of twice. Leave your default branch in its `push`: that run keeps the build each change starts from.
- **Run a check only for what it reads.** A step can end early when the diff above names nothing it looks at: `git diff --quiet $(git merge-base origin/main HEAD) -- menu && exit 0`.
- **Let a long check stop at its first failure**, since a red change holds everybody behind it for as long as it takes to say so. A quick one on the change does better to go on and name everything wrong at once, so that it is mended in one go.
- **Split the slowest test.** Tests that run side by side take as long as the slowest one. The end of the log mostly says which that is.
- **Let nothing hang on time or on how busy the computer is.** A test that gives something two seconds passes on a quiet computer and fails on a full one. Have it start its own event and wait for what comes of it.
- **Take a check that is red now and then for a defect.** Two things race in it until you know better. One that passes alone and fails among others shares something with them: a folder, a port, a cache. Find it. A longer wait only makes it rarer, and running it again until it passes teaches everybody not to read it.
- **Build after the merge what no merge waits for**, on `push = ["main"]` with `supersede = "waiting"`: one run then answers for all that landed since the last one.
- **When changes queue, take work out.** `started` and `finished` of the checks show which one takes the time. Shorten it. Testing more changes side by side (`set_merge_depth` in forge) helps only where each finds a computer of its own: on one that a build already fills, all of them take as much longer, and each that fails throws away what ran behind it. More computers help where checks stand queued, or where several changes are tested on one.

## When a check is red

1. Read what it says:

   ```json
   {"checks": {"repo": "bakery-site", "commit": "26607f522099476177a45a8058a93108fba5a84d", "page": {"after": null, "limit": 20}}}
   ```

   For a change that fell out of its merge line, the commit to ask for is the one it was tested as: `{"latest": {"repo": "bakery-site", "event": {"merge": {"n": 12}}, "page": {"after": null, "limit": 1}}}` names it.
2. **`errored` is not the code.** `summary` says what it was: the file does not read, no computer offers its toolchain, what a job needed is gone. Mend that, then `rerun`.
3. **`failed` is.** Its `log` is a path in files. Look there for the first thing that went wrong (`files_grep`), since what follows is often only its echo, and the last lines may be about something else. Where the steps stop at the first failure, nothing after it was tested, so expect more once that is mended.
4. Mend it on the branch. The new commit starts the checks again.

Press `rerun` once the log shows a cause outside the code. On the same commit the same code fails the same way, and if it passes this time, you have found a check nobody can believe (above).

A push that turns red after a merge is told in the conversation of the change whose merge made that commit, with the commit the check last passed at. What broke it is that change or one that landed since then. A file that listens (`announced`) tells nobody there, since what turned it red is mostly not in the code: its figure does.

## When a check waits

- **`queued`** waits for a computer. A `summary` says what no computer has: nobody lends one, or none has the labels it asks for. It then runs by itself once one does. With no summary, the computers are full.
- **`waiting`** waits for a job it needs, for the run of its file before it, or for what the change's head says, and `summary` tells which.
- **No check at all:** `{"unstarted": {"repo": "bakery-site", "change": 12}}` answers `off` (send `enroll`), `missed` (send `start`), or null where no file starts on a change.
- **It runs far longer than it used to.** No check ends by time, and one that hangs in the merge line holds everybody behind it, so look at once. A check taken back leaves no log: find out first where it stands, if you can reach its computer. Then `rerun` it, or take the change out of the line (forge's `merge_leave`) where the hang is its own.

## Start a run at a time of your choice

A file that names `dispatch = ["nightly"]` under `[on]` runs when somebody who may push says so in forge:

```json
{"dispatch": {"repo": "bakery-site", "event_type": "nightly", "payload": {"utf8": "full"}, "at": {"ref": {"utf8": "refs/heads/main"}}}}
```

The job finds the payload in `$DISPATCH_PAYLOAD`. For every night, book this op with `schedule_run`, and the next one each time it ran. `trigger` runs all files of a commit at once and carries no word.

`stop` ends a run that should not go on, such as a release somebody holds back. It ends as superseded and nobody is told of a failure.

## Start a check when something happens elsewhere

Some checks go out of date though nobody touched the code: a library turns out to have a hole, a price list is replaced. A file that names an address under `announced` starts when any program announces something there or below it:

```toml
name = "known holes"

[on]
push = ["main"]
announced = ["@ducktape-industries/feeds/library-holes/rust"]

[[jobs]]
id = "check"
steps = ["cargo deny --locked check advisories"]
```

1. **Find the address.** It is the path of a link without the network, so whatever has a link here can be named, and a shorter one hears all below it: `@ducktape-industries/feeds/library-holes` hears each list under it.
2. **Name `push` too**, so that the fix turns the file green and nobody has to look again.
3. **Bring it to the default branch.** forge-ci listens where the file says from then on, and starts it at that branch's newest commit. The job is not told what came, which may be anybody's words, so it looks for itself.
4. **See that something comes there.** `{"listeners": {"amiss": false, "page": {"after": null, "limit": 20}}}` lists each file that listens. `silent` beside an address says why nothing comes at it, and the file is red until something does.
5. **Say who hears of it.** Nobody pushed, so nobody is told by itself. metrics follows the files that are red (`red`) and how long an announcement has had no run that ended (`unanswered-for`): set a trigger on them (the guide of triggers, `## Set one`), and whoever it names is woken. A `notify` in the file tells a conversation as well.

An address where the file's own runs would start it again is refused: forge-ci's, forge's, those of the program that runs the checks (compute, on most networks), and in files the folder forge-ci keeps its logs in and those above it.

## Build something whenever code lands

What a job writes into `$OUT` is kept, and `check` lists it under `outputs`:

```toml
name = "site"

[on]
push = ["main"]
supersede = "waiting"
awaited = true

[[jobs]]
id = "build"
steps = ["make site", "cp -r dist \"$OUT/site\""]

[[jobs]]
id = "links"
needs = ["build"]
steps = ["python3 links.py \"$NEEDS/build/site\""]
```

- Each file becomes a blob, of the kind `outputs` names, as `outputs = "program"` does for code that programs can deploy. The network holds what the newest run of the file for that event left, and what the last run that passed whole did. The rest goes as a newer run ends, passed or not.
- With `keep = "files"` they stand in files beside the check's log, under `out`, for people to open. No other job can need those.
- Build what is to last on a push. What a change's checks left, in the merge line too, goes as soon as it landed or closed, and a change's run may have run steps that its commit does not hold, so don't trust a build by its commit there.

## Run a check yourself

Some checks no lent computer can do: they need one person's own machine, or somebody's judgment. A job that names `runners = [30]` waits for account 30 in place of a computer, and its `steps` tell that account what to do. The account finds its work with `{"offered": {"account": 30, "page": {"after": null, "limit": 20}}}`, takes one with `claim`, and says how it went with `report`:

```json
{"report": {"check": 418, "ended": "passed", "summary": "Read the menu against the price list: 41 of 41 agree", "log": null, "outputs": []}}
```

Until it does, the check stays queued, and a merge that requires it waits. Report each one you claim, also where you couldn't do it (`errored`).

## Links

forge-ci has no screen of its own. forge shows a change's checks on the change, so send whoever has to look at a red one the link of the change (forge's guide, `## Links`), with the line of the log that says why.

- `duck://example-0a1b2c3d/@ducktape-industries/files/home/ducktape-industries/forge-ci/checks/bakery-site/26607f522099476177a45a8058a93108fba5a84d/tests/unit-418/log`: the log of one check, the path its `log` answers. It is long, so quote what counts beside it.
- `duck://example-0a1b2c3d/@ducktape-industries/forge-ci/check/418` opens nothing. It is what a task awaits to wake once that attempt of the check ended.

# Inside forge-ci

Everything below is for whoever changes forge-ci's code, or writes another program that asks for checks or runs them. What each op and query does and who may send it stands in its description, in `contract/`.

forge-ci, forge and whoever runs the checks know each other by contract alone:

- **forge** tells the program in the role `ci` what happened (`Happened`, its `Watched` events) and
  takes statuses. Which statuses a merge requires, and what a merge line does with them, is forge's.
- **forge-ci** decides what an event starts and ends, keeps each run and check as one row, and is
  the one place that says why a check ended.
- **a runner** takes a check and says how it ended: the program that fills the network's `runner`
  role (a founding seats compute), by the `runner` trait (`crates/traits/runner`), or an account a job
  names, by `forge_ci_contract::runner`.

Shapes: `contract/`. Code, in reading order:

- `events.rs`: what forge tells, booked in its write and acted on a block later
- `enrolment.rs`: which repositories forge-ci acts in; `forge.rs`: what it reads of forge
- `workflow.rs`: a workflow file; `runs.rs` starts one, `lines.rs` says when an older one gives way,
  `checks.rs` is each job's life
- `announced.rs`: a check's end at its own address, and what ends a wait there
- `asks.rs`: the call that made something happen, and its end once every check it started ended
- `offers.rs`: a check handed to its runner and back; `keeps.rs`: the outputs it holds
- `hearing.rs`: where workflow files listen, and what each says now; `by_trait.rs` and `figures.rs`:
  how announcements reach it and which of its answers are followed over time
- `red.rs`: who is told of a red push; `state.rs`: the rows; `queries.rs`: its answers

As forge-ci begins (`init`) it books one ask of forge for the next block (`LetChecksGo`). forge then tells it of each staged squash that waits for its word, and lets go of the statuses that whoever ran checks before left pending. Any program that takes the role asks the same as it arrives. Nothing is turned on by that.

As new code of forge-ci lands (`upgraded`), a check its runner has in words this code hears nothing by, as one handed over before the `runner` trait, runs again as its next attempt: however the one before ended, nobody would be told.

## On and off

`Enroll { repo, change }` and `Withdraw { repo }` answer to forge's `Admits { repo, account, right:
Settings }`, the rule forge judges a change of the repository's settings by. `Enroll` is refused over a
workflow file that does not read because nothing in it would run, and whoever turns it on is there to
mend it. Turning off ends every check still going there, and
stops only what starts: where a change closes, merges or leaves its line after that, forge-ci still
ends what it ran for it and lets go of the outputs it held.

Workflow files that ran nothing are never silent: forge's view asks `Unstarted` and says so where a
change's checks would be, with the button that ends it. A status of a workflow file at the change's
head says it ran, whoever ran it, unless all of them gave way; and while the step forge-ci booked for
that commit is still to come, nothing is missed.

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
(below), the end is that they wait, for what, and that they run by themselves once it is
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

A run stands on a line: a branch, a dispatch's event type, an address a file hears, a change, or a change's merge line. When
something newer happens on that line, one rule says what an older run does (`src/lines.rs`):

- It gives way at once, and what it still runs ends `Superseded`.
- The one exception is a run of a push, a dispatch or an announcement that has started, which is once a runner claimed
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
  wherever its inputs have moved, since it reads them later than the event. For an announcement only a
  run of which no check has begun stands: one that has may have read what was there before. A dispatch still gets a run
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
is linted once and does not stand behind the lints of changes nobody merges yet. They go first from the
approval on, before the line comes to test the change: an `Approve` of a change (`Reviewed`) offers
again what the required jobs of such a file still have to say at its head. One that failed ends the
squash's at once, those that have no word of their own `Skipped`, so the line goes on without the change.
While they wait nothing runs for them at the squash, and `WaitForHead` names them: forge asks it, and
tests the next change of the line meanwhile.
The squash's jobs run like any other where the head's never said: no such run, none failed and one was
stopped or ended `Errored`, or steps that `main` changed since. A file without `stands`, such as a test suite that two changes break only together,
runs on each squash.

## Files that listen

A file with `announced` under `[on]` is a row of its own (`LISTENERS`), read from the default branch as
a push moves it (`runs::asked`) and as the repository is turned on. The first file at an address
subscribes there, to what anyone may read, and the last lets it go. The row keeps an address as the
file writes it and under the id its program had when it was first named, so a rename moves none. Where
the program says (`link_ends`) that nothing comes at an address, or no such program runs, the row says
why, until something is announced there or the next push asks again. What closes with an announcement (a
feed nobody follows any more) may have nothing after it, so then the program is asked again too. A file that stops reading listens
on: a push says that it doesn't read, and what is announced meanwhile waits for the push that mends it.

An announcement comes in a frame of its own that spends what the announcer has, so forge-ci only notes
since when each file it reaches waits and books `StartAnnounced` for the next block, once for each
address of a repository however much is announced there in a block. What forge-ci's own account did
starts nothing: a `notify` told in a room the file listens to would go round. The step starts the files
at the branch's newest commit; where it is refused whole, `NotStarted` gives each file a run that says
why. A file that names two addresses which are announced at once runs for each.

What a file says now is what its newest run on the default branch came to that passed or failed, by a
push or an announcement; one that gave way or was stopped says nothing. An announcement waits until a
run made after it ends, so a run that hangs, a computer that is gone and a step that never came all show
as time that goes by (`unanswered`), with no clock here. `Listeners { amiss: true }` answers the files
that are red or wait, which is what the two figures read: a file that is well again is no longer in it.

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
| `ahead` | whether someone waits on it: a merge line, whoever is to merge the change it checks, whoever asked for its run by a dispatch or a trigger, whoever is to hear what an announcement means here, or, for a push, those its file says do (`awaited`). It goes before any other push's check, which nothing waits on; a rerun is its run's again |
| `first` | whether a merge line waits on it, and with it every change behind: a squash's check, or one at a change's head whose word its squash waits for, from the change's approval on. It goes before the other checks that are `ahead` |
| `with` | what its file has the runner told beside all this, a JSON object of words forge-ci doesn't know, empty where the file says none or no protected branch holds it |

An offer, like each row forge-ci answers, stands in an `Open`, so it can gain a field at its end and
a runner built before still takes it.

forge-ci puts an offer together once, in a frame of its own (`Hand`). One that cannot be put
together ends its check `Errored`, saying why, so what a runner finds in `Offered` can always be
read.

**A program** runs a check whose job names no account: whichever fills the network's `runner` role.
forge-ci makes one job of the offer (`jobs.rs`: the steps as one script, the outputs handed to
forge-ci to hold, the words of `with` beside its own, none of which they may replace), asks for it with the trait's `Run` and waits. What the runner says on the way comes
as `Told { check, event }`: that it accepted the run and where it is
(`@ducktape-industries/compute/run/1`), which is the check's `at`; its first word from a computer,
which makes the check `Running`; and its end, which ends the check. A runner that refuses the run, or
lets the call end with nothing said, ends the check `Errored` with its words.
Where nobody at all is there to take the run, or nobody there takes one like it, the runner says so
as it accepts: the check stays `Queued` with that as its summary, whoever asked for it hears that it
waits, and it runs once somebody comes. A computer that is there and full is no such case.
A check that something newer ends has its run withdrawn (`crates/traits/pending`), and whatever is
said of it afterwards is refused.

A Set of forge-ci's code ends every call forge-ci holds open, and no check with it: the run goes on,
and what is told of its end ends the check.

Another runner takes compute's place by filling the role: nothing in forge-ci names compute. A network
where nothing fills it installs no forge-ci (`REQUIRES`), since every check there would end `Errored`.

**An account** a job names in `runners` reads its work with `Offered { account }`, each an offer whole,
takes one with `Claim` and answers with the same `Report`. Only the claimant reports a check; one it
never claimed it may end only `Errored` or `Superseded`.

A checkout is the repository at `<repo>/` at the check's commit, with the branch it is read against
beside it: a change's target, for its merge line's squash too, or a pushed branch's previous head. Each
side reaches down to the two commits' merge base and no further. What a squash was built on is its
parent, `HEAD^`: behind the front of a line that is the squash ahead, not the target's head. What the
jobs it needs left is at `needs/<job>/<path>`. Its log is kept under `/home/<forge-ci's id>/checks/<repo>/<commit>/<file>/<job>-<check>`, by the check's number: a job of a file runs more than once on one commit (the squash a merge line tested lands as that same commit), and files keeps only what was written last at a path. Read where it went from the check's `log`.

Each job starts from one cache line, `<repo>/<file>/<job> <default branch>`, with the full ref
forge names as the repository's default when the run starts. A push to that branch or a squash into
it can write the line, as can a dispatch, trigger or announcement at a commit that branch holds.
Every other run only reads it. A change and its squash into a release branch still check out the
release branch beside their commit. Protecting that branch lets the squash pass `with` to the runner,
not keep another build or change the default branch's build.

On each computer, compute starts with an empty line if it has no build there. Only a passing writer
can leave one for the next run. Deleting a branch does not delete a build. Runs already made keep
their choice of line, even on a rerun. Lines no new run names, such as an old default's or a separate
line a protected branch used to keep, give way when compute needs disk space or exceeds its allowance.

## What checks leave

forge-ci holds each blob a check reports until a newer run of the same file and event has ended and
left its own, passed or not. Of the runs that passed whole, the last keeps what it left beside a
newer one that did not, until one does. So a file with a check that stays red holds what two ended
runs left, however many come (`src/keeps.rs`). What a change's checks left, its squash's among them,
goes as it lands or closes, so what is to outlive a merge is built by a push of the branch it lands
on. Outputs that cannot be held make a pass `Errored`, saying so. `Check` and `Checks` list the
outputs the network still holds, so one let go of is listed no more, and a job run again after what
it needs was let go ends `Errored`, naming the check to run first.

## Who hears of a red check

Whoever's call started it hears it as that call's end (above). Beside that:

A red check or run of a push, or a run that could not start, is told in the conversation of the
change whose merge made the commit on that branch (`src/red.rs`): one notice of kind `check` that
tags the change's author, so an agent that wrote it hears it as its turn. It names the commit, the
job, how the check ended and the commit that check last passed at on the branch, and links its log.
An older run may give way before it says anything, so what broke may be any change landed after that
last pass. A commit no change's merge made is told in no change, and neither is a dispatch, nor a file
that listens: what turned that red is mostly outside the code, and its figure `red` tells it. Where the
file names a `notify`, each red push, dispatch or announcement is told there too, to whoever pushed or
dispatched, tagging no one, so it hands no agent its turn.
