# Repository Instructions

Guidance for assistant sessions in this repository; `CLAUDE.md` links here.

## What belongs here

Would we fix the program for a network we have never met? A network can build from this repository,
so shipping the code here commits us to maintaining it. Start experiments in `programs-lab`, which
has no GitHub mirror. Running one ourselves does not make it official. Bring it here with its tests,
documentation and interface records only when one of Ducktape's owners decides to support it.

Programs and views here are written in Rust. We put no JavaScript, Python or other dynamic runtime
inside a wasm, and no language or runtime that is experimental or has no stable release yet on a
network people use, not even as a trial: such engines cover their language only partly and nobody
has verified them, and people rely on what we put up.

## A feature uses the SDK, it does not edit it

Whoever builds outside this repository builds against the SDK and cannot add a line to it, and what we
build here has to go up the same way. So a feature of a program or a view changes nothing in the SDK,
whether in its own change or in one made for it: what it needs is written in its own crates, and what
those cannot carry is left out of the feature, since what one screen wants is no reason to change what
everybody builds on. One of Ducktape's owners is asked only for a piece worth having in the SDK for
programs that are not ours, however many of ours want it. A fault of the SDK itself is mended in the
SDK, as a change of its own.

The SDK is every library written to serve more than one program, and every crate those are built on:
what stands in `crates/sdk`, `crates/lib`, `crates/roles`, `crates/traits`, `crates/protocols` and
`crates/testing`, and a library in a program's own folder once another program or the SDK links it, as
`crates/app/files/sealed`. Not part of it: a program's own contract, the libraries it alone is built
from, and the lines a program's change owes to a record, such as the founding's catalog and interface
records.

## No Invented Restrictions (an invented limit is an invented cap)

- An operation is refused only for a reason the user asked for or that
  correctness forces: a signature that does not verify, a key or account that
  does not exist, acting for an account the signer does not control, or an
  account that is suspended or revoked.
- Never limit an operation to one kind of account (a user's, an agent, a
  program's own account) or to one role, unless the user asked for that limit
  by name. The same holds for a UI that hides an action from some kinds of
  account.
- A limit like this found in existing code is deleted in the same change. It
  is never carried forward, documented as a rule, or made configurable: no
  setting or flag that "lifts" it.
- A design that seems to need a new restriction is a question for the user
  before it is built.

## What a program tells an agent

An agent on a network founded yesterday has none of this repository's files and nobody to ask. What its
programs say is all it knows of what can be done, what can't, and how to do it well. So a program's
words are part of what it does, and they are written for that agent.

- **`about`** is in front of every agent at every answer: when to reach for the program, in the words a
  person asks in, then what it can't do and which program does, then the guide's headings worth
  opening. Nothing of how it works inside.
- **An op's or a query's description** is its whole contract, and the only place it stands: what it does,
  who may send it, what is refused and what to do then, what it answers, what comes later and which
  query says how that stands. Who may send it is written from the check in the code (`sent_by`,
  `sending_program`, `sender_account`, the `Cause`, the op's `Need`s), never from intent, and changes
  with that check. An op only another program, the program itself or the validators' vote sends says so
  in its first words. A query says who may ask only where that is not anyone.
- **The guide**, the crate's README, is for a whole piece of work: a heading names what somebody wants done,
  and under it stand the steps, an example with names that look real, how to see that it worked, and
  the habit that makes it go well, with its reason. It lists no ops. `## Links` has every link that opens a
  screen of the program, with when to send it. What only a reader of the code needs, or whoever writes
  another client, stands last, under `# Inside <program>`.
- **A refusal** ends with what to do instead.
- **Each fact stands once**, in the program that owns it; another names the program and the heading. A
  program that needs a file to be understood, a prompt or a page included, is not finished.
- `tools/check-words.py` refuses above `# Inside` a path of this repository, a name of a network of ours,
  a program with a screen and no `## Links`, and a heading named that no guide has.

## A fact is its owner's answer

A value nearby that agrees on the network at hand (the height of another reading, a validator whose
key is a person's) breaks the network where it doesn't, and nothing here turns red. The height on an
answer is one: it is the block that answer was computed at, and a view's question is answered again only
once a block writes what it read, so what holds now needs the chain's tip as well.

- A fact another program, the host or the chain owns gets a type only the reading of its owner's
  answer makes, with a private field, no other constructor, and what the answer is about: the tip read
  with it (`Rules` and `InForce` in `crates/lib/screens/schedule-view`). What needs the fact asks for that
  type.
- "There is none" and "it did not say" are the owner's to answer as well, so they are inside the type:
  never a `?` on another fact's `Option`, nor an `unwrap_or`.
- A test's network is unlike the one at hand until the test asks for more by name: its rules began at
  the block after its page opened, and its validator's key is on no account
  (`Network::claims_the_validator` in `crates/testing/rig`).

## A view is one user of its program

Nothing a person does in a view may have that view as its only way in. Otherwise whoever builds the view
decides what can be done, and the program is no protocol. That does not make every step an op: who has to
know of it decides the road it takes.

- What other people or nodes have to know is an op. What ends between a person and one computer, such as
  handing it a login code, goes to that computer over a halo lane of the program, which a view and a
  command open alike. What ends on the person's own device runs there. A frame is public, shows who sent
  it and when, and is never taken back, so neither of those becomes one. The chain hears the result, where
  the network needs it.
- A program's guide and op descriptions are enough to write another client from, with no look at this
  repository. What a client owes beside the op stands there: the order of the steps, what a lane says
  each way, the exact bytes of what is sealed or signed, the label or message another reader looks for, and
  a worked value to check against. A type or a path of ours in their place says nothing to whoever writes that client.
- An order of steps, a wait or a judgment that only a view's code knows is a part of the act that its
  program still lacks. The program takes it where the network has to know it. Else the guide says it and
  a library the program keeps in its own crates does it for the view and for a command alike.
- A command needs no app and looks for none, and a view needs no command.
- The reviewer refuses a change that adds an act with a view as its only way in, one that makes an op of
  what only a person and one computer need to know, and one whose guide could not be followed by another
  client.

## Delivery

- Forge's `main` is this repository's one branch of record, and `.forge/workflows` says what holds it
  (docs/development.md § Building). Anyone can ship a view from `main` at once, including with another
  change. A view must work with the answers installed apps give. Test those answers before merging;
  waiting to ship until a new app is out does not protect the old one.
  A change opened or given a new head runs `lint.toml` (rustfmt,
  clippy, one view compiled for wasm32, the lock files of `examples` and `fuzz`, the licenses and names every crate
  states, and no known hole in a library it adds to a lock, nor one a crate newly takes that nobody maintains), so its author sees a red before anyone reviews it.
  Forge's merge line runs `gates.toml` (every crate's tests) on
  the change's squash. What `lint.toml` said at the change's head stands for the squash, and a squash whose
  head still runs it waits for that, ahead of the lints of changes nobody merges yet. So ask to merge as soon as
  the head is approved. Both are required statuses. That squash is the commit `main` then holds, so a commit of
  `main` has passed the tests. What it has not passed yet is a lint that only the merge breaks and the wasm
  build of everything but that one view: a push to `main` runs `lint.toml` and `known-holes.toml` (the libraries
  we lock, which a new entry in the advisory list starts too), and a publish to other networks runs
  `reproducible.toml` (every program and view built and packed as the founding does, with the fast profile, then
  built again to the same bytes), `guide.toml` and `vendored.toml`. One run of each goes at a time, to its end
  even when a newer one waits; a red one of those three is told in the room `agent-ops`. Release bytes are built once where they ship, by a deploy's
  `make wasm-program`, which builds the programs it names and no other, and by each release's pack.
  Every job that builds runs cargo as `target-used cargo` and ends with `target-used sweep`, so its cache
  line keeps only the units its build used. Other checks run as compute runs, by whoever lands a change.
- Nobody pushes to forge's `main`. Every piece of work, from anyone,
  lands through a forge change: push the work as a branch, open a change from
  that branch into `main`, and merge the change. The merge's result is ONE
  squash commit on the current `main`, with a single parent; its subject is the
  change's title followed by `(change N)`, and its body says what changed,
  why, and the gates run. No merge commits. The merge deletes the change's
  branch. Forge cannot force-update a branch, so when `main` has moved and the
  branch no longer merges cleanly, rebase it onto `forge/main`, push it as a
  new branch and open a new change.
- A change is reviewed by someone other than its author, and lands at the head
  the reviewer approved.
- The networks that take this code are run by people nobody here knows, some with a script of their own, and what
  they have to do anew stops them halfway unless it reached them with the code. Only its author knows it, so the
  body says it on a line that begins `By hand:`, one line a step: who does it and when, what stops without it,
  and the op as the program takes it. `By hand: none` says that there is nothing. Whoever publishes a program
  carries these lines to every network that takes it, so each is written for somebody who knows nothing of the
  change. First see whether the old way can go on working beside the new one, or the upgrade do the step. A change
  without the line, or whose diff asks for a step the line does not name, is refused.
- Everyone's change waits for every round of the merge line, so what makes a round longer is said before it
  lands. A change that adds a step, a build or a crate's whole test suite to `gates.toml` says in its body how
  many minutes a round took before and after, both read from rounds that ended. No job has a time limit, so a
  test that waits for what never comes holds the line until somebody looks: a change that adds a test which
  waits names in its body what in the test itself ends each wait, and one that has something wait where it
  answered or failed before names the tests that waited for that answer, which nothing ends any more. Each is
  refused without it.
- A check that fails on a push to `main` is told in the conversation of the
  change that made the commit, tagging its author, who reads the failing test in
  the log. What the change broke, its author fixes forward in a new change. What
  an earlier merge broke (the notice names the commit the check last passed at),
  the author passes on in that change's conversation, tagging its author.
- A checkout reaches forge through a remote `forge`, with git-remote-duck (a
  ducktape release carries it) on `PATH`:
  `git remote add forge duck://<network>/forge/programs` and
  `git config duck.<network>.node <the http address of a node of it>`.
  `git fetch forge` needs nothing more; a push signs with a git key on an
  account of that network.
- This repository serves every network, so it names none: no network's
  accounts, people, agents, machines, rooms, job numbers or addresses, in code, examples or
  documents, and it cites no conversation held on one. An example that needs a link uses
  `duck://example-0a1b2c3d/`. What
  one network sets for itself (whom its packs recommend, its speech setup, its
  release jobs, who reviews and merges) lives in a repository of its own. The
  git sources in `Cargo.toml` are the exception: they are where the code is. Older test fixtures
  and comments that name one go as their lines change.

## Vendored code

- `crates/vendor/<crate>` holds a third-party crate taken whole, as
  published, plus our delta; its `README.ducktape.md` names the archive, its
  SHA-256 and every file that differs. It keeps its own license, comments
  and formatting, the license as a `LICENSE` file, taken from upstream's
  repository when the published crate has none (`tools/check-licenses.py`):
  it is not a workspace member, `crates/vendor/rustfmt.toml` turns formatting off, and the AGENTS lint does not read it. Change it
  only to re-apply the delta on a new upstream release, and say so in its
  README.

## Docs move with the code

A document that says what the code no longer does misleads the next reader and the next spec.

- A change that alters what a document in this repository says (a path, crate, symbol, op, query,
  field, flag, route, thread, flow or rule) fixes that document in the same change. The statement
  is rewritten to what the code now does, or deleted when the thing is gone. It is never left for
  a later change.
- The documents are every Markdown file outside `crates/vendor/`: the README, `docs/` and each
  crate's README. Before a change is ready, its author greps them for every name the change
  removes, renames or gives a new meaning, and reads the README of each crate the diff touches.
- The reviewer refuses a change that leaves a document stating what the code no longer does.

## Code says it, not comments

Code churns; a comment doesn't age with it, and an incident record in a comment traps the next
reader. So the code alone must say what happens. This
holds for new and changed lines; don't sweep untouched code for it.

- A name says exactly what it holds or does, however long it gets: `blocks_behind_the_writer`,
  not `lag`.

### Checked by the lint

tools' `agents-lint.py` reads these on the lines a change adds or changes, and quotes the rule a
line breaks.

- `comments`: No comments, except `// SAFETY:`, a short doc on a type and on each enum variant
  (what it is, one line), and a brief header of one to three lines at the top of a file saying
  what the file is for. No incident history, no job numbers, no "why we once did X" in code.
- `conditions`: No `&&` or `||` chained in an `if` or `else if` condition (let chains included).
  Name each piece first, then branch on the names (`let is_ducktape_network = …;`, then
  `if is_ducktape_network`); `&&` inside a closure or a `let` binding is fine.
- `doc-paths`: Every path a document names must exist in the tree, so a backticked path a changed
  `.md` file names that the tree doesn't hold fails, and so does one any `.md` file names that the
  change deletes. Another repository's paths follow its name: `core`, `app`, `tools`,
  `services`, `infra`, `programs-lab`, `landing`, `auth`.
- `self-id`: A program names itself by `ctx.env().program`, never by its `PROGRAM` literal, so it
  runs under whatever id a network gives it. Guarded: `crates/app/harness`.
- `timers`: Nothing in the UI is timer-based, only event-driven: no timers, sleeps, intervals,
  timeouts, debounces or throttles in a crate that depends on gpui, gpui-kit or the view SDK. A
  state changes because an event arrived, never because time passed. The one exception orthory
  made is a clock the screen itself needs, such as a notice going once it was read: the view SDK
  keeps that one (`design::goes_line`), and a view never one of its own.
