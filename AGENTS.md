# Repository Instructions

Guidance for assistant sessions in this repository; `CLAUDE.md` links here.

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

## Who May Call Each Op

- Each program's README contract names, for every op, who may call it:
  any account; anyone; programs only (a call from another program); one
  named program or a role's program (forge only, the egress role only);
  the owner of what it writes, or whom that key's access list names; the
  program's own scheduled run; a member node; a validators' vote.
- Write it from the check in the code (`sent_by`, `sending_program`,
  `sender_account`, the `Cause`, the op's `Need`s), never from intent, and
  change it in the same change as the check. An op with no check says
  "anyone". Queries are answered for anyone unless the contract says
  otherwise.

## Delivery

- This repository lives on duckpond's forge as `programs`, and forge's `main`
  is its one branch of record. Its CI (`.forge/workflows`) runs the
  interfaces check, rustfmt and clippy (`lint.toml`), the harness tests and the wasm build,
  every program and view built and packed as the founding does but with the
  fast profile (`make WASM_PROFILE=fast wasm-founding`, `gates.toml`; release
  bytes are built once where they ship, by a deploy's `make wasm-program` and
  by each pack), and
  every crate's tests with the check that no test file names the live node,
  since tests found a local network (`tests.toml`). Every job that builds runs
  cargo as `target-used cargo` and ends with `target-used sweep`, so its cache
  line keeps only the units its build used. A change opened or given a new
  head runs `lint.toml` alone, so its author sees a format or lint failure
  before asking to merge; forge's merge line runs the required `lint.toml` and
  `gates.toml` jobs and `interfaces.toml#schema` once on the change's squash
  before it lands; and a push to `main` runs `tests.toml`, a newer push
  replacing the older push's run, and `release-pack-development.toml`, the
  development channel's programs pack. Its other checks run as compute runs, by whoever lands a change
  (docs/development.md § Building).
  Nothing is mirrored to GitHub, and nobody opens a pull request or an issue
  there.
- Nobody pushes to forge's `main`. Every piece of work, from anyone,
  lands through a forge change: push the work as a branch, open a change from
  that branch into `main`, and merge the change. The merge's result is ONE
  squash commit on the current `main`, with a single parent; its subject is the
  change's title followed by `(change N)`, and its body says what changed,
  why, and the gates run. No merge commits. The merge deletes the change's
  branch. Forge cannot force-update a branch, so when `main` has moved and the
  branch no longer merges cleanly, rebase it onto `forge/main`, push it as a
  new branch and open a new change.
- Duckpond's agents open changes with their harness tools. Operator
  workers use `forge-change.sh` in the operator workspace
  (`/mnt/data/code/qa/.local/duckpond/operator`), run from a worktree forked
  from `forge/main`: `forge-change.sh open programs SLUG TITLE BODY_FILE` pushes
  HEAD as `operator/SLUG` and opens its change into `main`, the title and body
  being the squash commit's subject and body; `forge-change.sh merge programs N`
  builds the squash commit on the current `main`, publishes it as
  `operator/SLUG-merge`, merges change N and waits until forge confirms the
  merge.
- Who merges a change: a change from duckpond's agents is reviewed by
  reviewer (account 56) and merged by the agent that built it, at the head
  reviewer approved. Operator workers merge their own changes. eddy (account 18) merges his own
  changes, and the changes brought over from his GitHub pull requests are his
  to land; chief merges one of them only if eddy agrees.
- A checkout reaches forge through a remote `forge`, with git-remote-duck
  (ducktape release `git-remote-duck-7acf453`) on `PATH`:
  `git remote add forge duck://duckpond-725bcad1/forge/programs` and
  `git config duck.duckpond-725bcad1.node https://duckpond.ducktape.industries`.
  `git fetch forge` needs nothing more. A push signs with a git key on a
  duckpond account: operator workers set
  `DUCKTAPE_HOME=/mnt/data/code/qa/.local/duckpond/operator DUCKTAPE_DEVICE_KEY_STORE=file`
  (`forge-change.sh` sets both itself), the workspace holding account 22's
  "operator git" key.

## Vendored code

- `crates/vendor/<crate>` holds a third-party crate taken whole, as
  published, plus our delta; its `README.ducktape.md` names the archive, its
  SHA-256 and every file that differs. It keeps its own license, comments
  and formatting: it is not a workspace member, `crates/vendor/rustfmt.toml`
  turns formatting off, and the AGENTS lint does not read it. Change it
  only to re-apply the delta on a new upstream release, and say so in its
  README.

## Docs move with the code

A document that says what the code no longer does misleads the next reader and the next spec
(orthory eng 14702/14704).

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
reader. So the code alone must say what happens (orthory, dm-15-17 305/309, #duckpond 271). This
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
  `services`, `infra`, `qa`, `programs-lab`, `landing`, `auth`.
- `self-id`: A program names itself by `ctx.env().program`, never by its `PROGRAM` literal, so it
  runs under whatever id a network gives it. Guarded: `crates/app/harness`.
- `timers`: Nothing in the UI is timer-based, only event-driven: no timers, sleeps, intervals,
  timeouts, debounces or throttles in a crate that depends on gpui, gpui-kit or the view SDK. A
  state changes because an event arrived, never because time passed (orthory, mobile QA 72).
