# compute

compute runs confined builds and tests on the computers it is placed on. A run is a command
with its inputs. compute hands it at once to the node whose compute slot's terms take its want,
whose offer holds the toolchain it names and which holds fewer runs than its slot runs at once (8
unless the node's owner says otherwise with `at_once`), the one with the most places free: a small
machine fills last, which leaves its places for the runs no other takes. A run handed so
books no `unclaimed` expiry, which only a run left waiting needs. With no such node
the run waits in one queue, indexed by its kind (account, labels, toolchain), until a place frees:
when a node's run ends, its node gives it back or the node's offer, limit or terms move (`fill`),
compute hands that node queued runs it takes. Each place goes to the account that holds the fewest
of that node's places, the one waiting longest when several hold as few, so one account's many runs
hold up no other's. Which of its own runs the others wait on is the asker's to say, as the `turn` of
a run's body: `first`, `ahead`, none said, then `last`, and of one turn the oldest. A run counts only
the places its account's runs of its own turn and of those before it hold, so what an account asks
for later turns holds up none of what is waited on: it gets places for a turn while it holds fewer
of that turn and those before than the others hold. A run whose turn is `last`, one nobody waits on,
goes only while no other waits for the place, whoever's it is, and how long it has waited puts no
other run of its account earlier. The node starts every
run it is handed at once, the machine's OS shares its cores among them, and the run's log and out are kept in files
under the folder it names. A stopped node holds at most its slot's runs and is handed nothing
more; `lost` hands its runs again once it holds compute's placement no more. A run ends once, on the
chain, and that end is what its asker hears: `cancel` ends it there and then, without waiting for a
node that may answer no more, and leaves a row that asks the node to stop the run. The node follows
those rows, also the ones written while it was away, stops the run, keeps nothing of it and takes
the row away with `stopped`; `lost` takes away a gone node's. A network starts with no node running
compute: a computer is attached when someone asks for it, as below.

To see who waits and what each computer runs, ask `glances {node, page}`: the open runs in short, the
waiting ones without a node and those handed to it with one. `queued` and `handed` answer the same
runs whole, each with its command and inputs, and `run` one of them.

## Attach a computer

Attaching takes a computer that confines runs, a halo on it that is its owner's and compute placed
on it, in that order, then its owner's offer where runs need more than the system's folders, and one
run to try it. An agent does them with
the node's owner. What only the owner or the validators' vote may send, the agent asks as an
approvals request (`ducktape-industries/approvals` `ask_from`, a role's op as `target: {vote: {role,
op}}`, `from` the message that asked for the computer), one at a time, and goes on once its frame
applied. Below, `<compute>` is this program's id as the programs roster names it, the one this guide
was read under.

1. **A computer that confines runs.** Linux with systemd, where the halo's cgroup v2 is delegated
   to it (by the service step 2 installs, or, for a node or halo started from the app, a shell or
   `ducktape start`, by the user's systemd as it starts) with `bwrap` (bubblewrap) on its `PATH`;
   or macOS,
   where Seatbelt confines each run. Use a halo that runs all admitted jobs under the operating
   system account the operator chose for it. Do not give it administrative privileges or install
   a helper to switch accounts. If a build requires either, do not offer it for compute. On macOS
   tools must use the run's writable folders, not the host account's shared temporary files or
   caches. Other systems run no compute. A run fetches its forge inputs inside its confinement
   with the `git`, and gives their files their times with the `awk`, `find` and `xargs`, of the
   folders it reads (step 6), and `git-remote-duck` needs no install: each of
   compute's steps runs the halo's own under that name.
2. **A halo on it.** A founded node runs a halo of its own already, keyed by
   `halo/identity.key` in the node's workspace. For another computer the owner copies a line in the
   app, under Nodes, Add a computer. Run on that computer, the line installs the release's `halo`,
   gives it a service (on Linux with the delegation step 1 names) and brings it in as the owner's,
   with nothing to claim. Where the release's `halo` is installed already, `halo join` with
   all that the line holds after `sh -s --` does the same: the web addresses the network is found at
   and the invite. The line is an invite for one computer: whoever says it first has their computer
   listed as the owner's, so it is handed over privately, and the next one is refused. Said again on
   the same computer, it starts the halo afresh. halo `nodes_of {owner}` lists the nodes an account owns. A computer that joined with
   `--owner` instead of an invite waits: halo `nodes` names the account it waits for under `asks`,
   and that account takes it with halo `claim {node}`.
3. **Check that it confines runs.** The halo reads this once as it starts. halo `hosting {key}`
   answers what the node takes: `process` among `takes` means it runs confined work. Without it,
   the line and the halo's log name each thing missing (the table below); fix it, start the halo
   again, as saying the line again does, and read `hosting` again. `chain_places` false means the
   owner has not let the chain place there yet: the owner sends halo `attach {node, attached: true}`.
4. **Check that its key has an account.** A run's log and out reach files as blobs the halo signs
   with its own key, and files takes them only from a key that acts as an account. The invite in
   step 2 gives the key one, as a claim does, and the founding for a founded node's own halo. halo `writes
   {key}` answers its `account`, or in `why` the reason it has none. A node claimed before claims
   did so gets its account from halo's own upgrade.
5. **Place compute.** The validators' vote places it, so that the slot takes every account's
   runs: `{vote: {role: "halo", op: place_on {node, program: <compute>, folder: null}}}`. A slot
   the owner places takes only the owner's runs that want the node by its own label, `node=<key>`,
   and no repository's checks, and a `place_on` over it leaves whom it takes as it is. The vote opens
   that one to every run with a vote of halo's own `terms`, `{"vote": {"role": "halo", "op": {"terms":
   {"id": <the slot>, "terms": {"labels": [<those it has>], "reserved": false, "callers": null}}}}}`:
   halo `does {node}` answers the slot's id, and `<compute>` `terms {node}` the labels it has, which the
   owner's own runs go on naming it by.
6. **Offer more than the system has.** From then on the computer takes the runs that need no more than
   the system's own folders: a run finds its tools there, and connects to the
   node alone. Where runs need more, the owner sends `<compute>` `offer {node, offer: {read, toolchains,
   connect}}`: `read` the host folders a run may read, `[]` the system's own and any others in place of
   those, so an offer that adds Xcode's names the system's beside it, `toolchains` each a name and
   a folder the host holds, `connect` the TCP ports a run may reach, on any host, beside its own node,
   where it fetches its forge inputs (`[]` or `null` its node alone). `offer {node, offer: null}`
   withdraws the computer, which is handed nothing more until its owner offers again or compute is
   placed on it anew. A computer that had no offer while every run needed one waits for either as
   well, once a network's compute is upgraded. The owner's
   `at_once {node, runs: 2}` lets it take two runs at a time; it takes 8 where nobody said. Before the
   computer restarts, `at_once {node, runs: 0}` empties it: it is handed nothing more and what it runs
   goes on to its end, which `glances` of the node shows. Its offer stands meanwhile, so nothing that
   waits for it is told that nobody takes it. Then `at_once {node, runs: null}`, or the number it had,
   fills it again.
7. **Try it.** A run is a program's call (below), so try it through forge-ci: turn it on for a forge
   repository (forge-ci's `enroll {repo, change: null}`) and push to it a commit holding, as `try.toml`
   among its workflow files:

   ```toml
   [on]
   push = ["main"]

   [[jobs]]
   id = "try"
   runs-on = []
   steps = ["uname -a"]
   keep = "files"
   ```

   forge-ci hands the job to compute, which runs it as one run, and reports it to forge as the
   commit's status `try.toml#try`; it passed when the status says so and files holds the check's
   `log`, with what the job wrote to `$OUT` in the `out` folder beside it.

| The halo's log, a refused `place_on` or a run's end says | Fix |
|---|---|
| `bubblewrap is not installed: …` or `bwrap is not on this computer's PATH` | install bubblewrap, then start the halo again |
| `this kernel's Landlock is ABI …, below ABI 6 (Linux 6.12), …` or `this kernel offers no Landlock …` | run a kernel from Linux 6.12 on |
| `bwrap gives a run no /proc of its own: …` | let the sandbox mount `/proc`: in a container, unmask `/proc` |
| `start it where systemd's user manager runs, or as its service with Delegate=yes and DelegateSubgroup=halo` | start the node from the app or a desktop session's shell, where the user's systemd runs, or run the halo as the service step 2 installs |
| `confined runs need Linux or macOS, …` | use a Linux computer or a Mac |
| `the chunks were refused: … this frame holds none` | step 4 |

## A run's body

A run's body is JSON, and compute's contract crate holds its one type, `Body`: a caller writes it
with `written`, and compute reads it with `read` as it takes the run. A field compute does not know,
or a value that is not what its field takes, is refused there by its name, so no run starts as less
than its caller asked; an optional field may be left out or null. compute's placed code turns it into
the steps its halo runs (`process` `Steps`), so the halo knows nothing of it. The body grows by an
optional field, in a Set of compute that ships before any caller writes it.

- `command` (texts, required) runs in `work`, or its `workdir` beneath `work`, with `toolchain`
  (a name the offer holds) and `env` (texts; a name is not empty and holds no `=` or NUL), then
  `WORK`, `OUT` and `CACHE` naming the run's `work`, `out` and build line, and `git-remote-duck`
  on its `PATH`.
- `inputs`, each `{path, forge: {repo, commit, depth?, target?}}`, `{path, files: {path,
  snapshot?}}` or `{path, blob}`, lands at its `path` in `work`. No path reaches above `work`,
  and no input lies in or above another, so none is written through another's files or into a
  repository's `.git`. compute holds the blobs its inputs name from when it takes the run, queued or
  at a node, until the run ends, so whoever put them may end their upload meanwhile. A blob the
  network does not hold as the run is asked is held by nothing.
- A `files` input is read as the run is asked, at its `snapshot` or else as files stands: a file
  becomes the chunks that hold it, a folder one input for each file under it. However long the run
  waits, it is placed what files held then. A path or a snapshot files does not hold, and a link, are
  refused there and then. A placed file is not executable, so a script is run by naming what runs it.
- A forge input is a repository whose `origin` is the forge repository, checked out at `commit`
  by a step of its own before the command. With `depth` (a count above 0) it holds that commit
  and the commits under it to that depth; without it, the commit's whole history. Both come
  through a git line the node keeps for every run, which only these steps see: forge sends the
  line what it lacks, and the checkout gets its own copy from there, so no command reads or
  writes the line. A checkout begins with nothing, so a depth asked of forge brings it the whole
  snapshot: only one of a repository the line has never held is. A `target` (`{branch,
  commit, depth?}`) is fetched the same way and `refs/remotes/origin/<branch>` names it.
  `refs/placed/commit` names the input's own commit: git tells a server only what a ref
  reaches, so a command's own `git fetch` there brings what the checkout lacks and not the
  whole repository again. A commit is a full lowercase hex id, a repo a name forge takes, a
  branch a name git takes that does not begin with `-`, so no text of a body reaches git as an
  option. Where the source does not come, because forge lacks the commit or did not answer, the run
  ends `errored` and not `failed`, git's words in its log: its command never ran, so it says nothing
  of the code. forge alone holds commits, so a run that makes one another run needs pushes it to forge.
- `cache` (`{"line": text, "writes": true or false}`) names the build line the command sees at
  `CACHE`, one of the requester's own lines; without it the requester's own line, written. The line
  keeps the time each file of the last kept run's forge inputs came with, in its `times` folder, and
  a file whose content is the same gets that time back before the command, so a build tool that goes
  by file times, as cargo and make do, builds again only what changed. A file the last command
  touched, and every file of a folder that gained or lost a name since, is as new as its checkout.
  Every run that writes a line passes this step, one with no forge input too, so the times are never
  of another checkout than the builds beside them. A compute that lacks the step breaks that, so the
  code Set after such a rollback keeps its times in a folder of another name.
  A toolchain's own variables may point a build tool into the line, as cargo's `CARGO_TARGET_DIR`: a
  run that builds two trees gives each a folder of its own under `$CACHE`, or one is linked with what
  the other built.
- The git dependencies a build fetches, which cargo keeps in the build line where the toolchain's
  `CARGO_HOME` points into it, are kept in a line of their own as well, one for each requester and
  the forge repositories its inputs name. cargo fetches a dependency's every branch with its whole
  history to find the one commit a build names, so a build line that holds none, new or emptied to
  make room, gets them from there before the command. A run that writes its build line puts back
  what it fetched later than what is kept there. No command sees that line, and a run with no
  forge input has none.
- `turn` says who waits on the run, and so when it goes among its account's queued runs: `first`
  where every other of them waits on it, as on a check of a merge line; `ahead` where someone does
  (`"ahead": true` is the earlier word for it, and a body says one of the two); `last` where nobody
  does, as on a test somebody runs for themselves. A `last` run waits while any other run, of any
  account, waits for the place it would take, so while computers are full it does not start. A run
  that says none goes between those two.
- `keep.outputs` `files` (the default) commits each file of `out` under the run's keep folder's
  `out/`; `blobs`, or a `keep.kind`, puts each as a blob of that kind (`output` unless
  named), which compute holds under that folder as a file there would stand: the output of the same
  name of a later run keeping to that folder takes its place, and it goes once the folder does, by
  a removal of it or of one above it, or by a move elsewhere. files tells no one below a folder that
  it went, so compute looks as runs end, at the next two folders each time, and one of a few hundred
  is let go of within as many runs. A program that goes on naming an output after that holds it on a
  line of its own, as programs does from the block a change naming it is scheduled in. The outputs
  of a CI program's check are that program's to hold. The run's log is kept as `log` there.

## What a run tells

A run tells its caller events (`Told` in the contract crate), each a word and one JSON value on the
`event:` and `data:` lines of a text/event-stream answer:

- `alive` `{run, log?: {bytes, line}}`: a beat of a run handed out before compute stopped asking its
  nodes for them. Nothing sends one now.
- `note` `{line, accepted?: {run}, requeued?: {run, node, why}}`: a line for a person, and with
  `accepted` the id to cancel the run by, or with `requeued` why it starts again. Each line names the
  run by its number and its body's `label`, or else its keep folder, so two that go at once are told
  apart. Where no computer offered takes the run as things stand, the accepted line says so and what
  the run wants: it waits, and starts by itself once one does. One that is only full is no such case.
- `ended` `{run, outcome, exit_code, line, tail, kept, outputs, node}`, the last one: `outcome` is
  `passed`, `failed`, `errored` or `cancelled`, `kept` `{path, snapshot}` says where its log and out
  are, or is null when none were kept, `outputs` lists `{path, blob, size}` when they were kept as
  blobs, and `node` is the key of the node that had it, or null where none did. A run that passed and
  whose folder files did not take ends `errored` where that loses its out, since it was asked for
  what it leaves there: out files, and blobs too, which compute holds only while the folder stands.
  One that lost only its log keeps its outcome, and its line says that the log is gone.
- `refused` `{run, error}`, the last one of a run that never started.

A reader passes over a word or a field it does not know, and takes an outcome it does not know as
`errored`, so compute may add either in a Set of its own.

Every run is asked of its halo as one `Steps` ask; a halo whose `process.takes` does not name
`Steps` refuses it, and the run ends refused with the halo's words.

## Announced

compute announces each run at the subscriptions role, at the run's own address
(`@ducktape-industries/compute/run/<n>`), in the words of what was asked for
(`crates/app/subscriptions/README.md`):

| Kind | When | Settles | Asks |
|---|---|---|---|
| `asked` | the run is taken; one refused at once never is | no | no |
| `started` | a computer is handed it, again each time it goes to another | no | no |
| `ended` | it passed or failed | yes, closed | where it failed |
| `errored` | it could not run or be kept: refused by its node, cut, expired, its folder refused | yes, closed | yes |
| `withdrawn` | it was cancelled | yes, closed | no |

A run asked with a low turn may wait for hours for a place by its asker's own wish, so what a computer
keeps anyone waiting for is the time from `started`. Exactly one of the last three comes, as the run
closes, by the account that asked for it, with `{ run, outcome }` as an `ended` line of the stream as
its event. The first two name no account: Now shows what an account did last, and a run has no name
there. `LinkEnds { paths, page }` answers for that address what ends a wait there (the link_ends
contract, `store::ends`): `Comes` until the run has ended, `Came` from then on, and null for a run never
made and for any other path.

## Who may call each op

- `run`: a program's call, never a key's own frame: compute delivers the run's events to its
  caller and answers the call when the run ends, so a signed `run` is refused `wrong_state`. A caller
  that gives an empty `deliver` hears no event, and the answer says how the run ended: an HTTP
  response whose JSON body is what `ended` would have told. The
  run is the account the calling program acts for, or the program's own account. An account
  runs through a program that calls compute for it: harness runs an agent's tool step that names
  `compute` (harness's guide, "### Running on a compute machine").
- `check`: a program's call, by the contract a CI program keeps with whoever runs its checks
  (`forge_ci_contract::runner`). An offered check is one run of the calling program's own account.
  compute claims the check once, with the run's `duck://` address, as a node is first handed the run,
  so a check whose run waits for a place is not claimed; where no computer of the network offers, or
  none of those that do takes the run, it says so once as it queues the run (`Untaken`), so whoever
  asked for the check is not left to wait for an end that may never come; it tells the program nothing of the run's
  beats, and reports how the run ended, whatever ended it. A check withdrawn, claimed or not, cancels
  its run, and no report follows.
- `offer`: the node's owner, who also withdraws the node with it.
- `cancel`: the account the run is for, or the program it was asked through.
- `stopped`: a node, of its own runs alone.
- `events`, `end`, `kept_files`, `requeue`: the node the run is handed to, by its own
  key.
- `at_once`: the node's owner.
- `fill`: any account, or a node an account claimed; compute's placed code sends it whenever it reads its slot's terms.
- `expire`: compute's own scheduled run for that run.
- `carry_on`: any account, or a node an account claimed: the next page of what an upgrade began (`crates/sdk/moves`); nobody has to
  send it.
- `lost`: any account, or a node an account claimed. It acts only on a node that holds compute's placement no more, and takes away its offer
  and how many runs it runs at once only when halo lists the computer no more.
