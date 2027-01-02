# Development

## Programs and roles

A program's contract crate, its folder's `contract/`, holds its name, its
`Op`, `Query` and `Reply`, the rows they carry and `Contract`, the type that
names it. The program's own view and node code speak by it. Everybody else asks whichever
program fills a role, by the role's crate (`crates/roles`) or a trait (`crates/traits`), and links
another program's contract only as one of the pairs that founding's `tests/named.rs`
lists ([docs/roles.md](roles.md), "Who may know a program by name").
A program's own code is linked by its wasm crates, by its
own code on a node (`halo`), by founding and `rig`, which seat real programs,
and by tests' `[dev-dependencies]`. founding's build script refuses any other
link, and a program with no contract. A wasm crate exports its program and
nothing else, so its manifest says `test = false`: a crate without that line
links a test program on every landing, with or without a test in it, and a
crate with it runs none of its own tests. A library whose source holds no
test says it too, as most contracts do. A library that has tests in its
source and still says `test = false` has them built by another crate, as
`crates/testing/view-unit-tests` does for `view` to compile them unoptimized.
founding's `tests/test_files.rs` names a library that breaks either rule. A program is a cdylib
for wasm32 the host loads by blob id; a view is a cdylib for wasm32 the
desktop loads from a file. Both run with a `usize` of 32 bits while every test
runs with 64, so a product of two counts is taken in `u64`: no test sees it
wrap. The host (runtime, state, blobs, node, consensus,
the daemon and the CLI) lives in core; tests link it at the revision
`Cargo.toml` pins, and `abi` comes from the same revision.
What is not wasm lives elsewhere, except four crates. `crates/sdk/pack` packs
one program from the files its crate wrote, and a founding from packed
programs, and links no program, so a program built in another repository packs
with it as one built here does (`tools/pack.sh`). `crates/founding` links
every program here, writes what each one's code carries, and says which of them
a founding seats and offers. `crates/founding/program-parts` links the one program its
feature names and writes what that one's code carries, for a deploy.
`crates/lib/encryption/ducktape-sealed` is a command of a person's own computer: it opens
their encrypted rooms, folders and mail by the libraries the views open them by, so it
stands beside those, and core's release ships it beside `ducktape`, which links
no crate of this repository.

The kernel calls the boot programs by role, never by id. Each program
states the roles it fills in its code (`Program::FILLS`, and a protocol role by
`Program::CROSSPOND`), and a pack writes them
on its `[[programs]]` entry in `founding.toml` (`roles = [...]`): `programs`,
`validators`, `identity`, `blobs`, `awaits` and `halo` always
(`abi::role::REQUIRED`), and any other the founded programs fill. access states
none, since its write lists rule only where the vote gives it the `access` role,
so a founding leaves that one unfilled, and on a network that fills no
ownership role, no write is guarded. The programs role keeps that table from genesis
on, and only the validators' vote changes it, by publishing a program with
the roles it fills. Every `Env` carries the table (`env.roles`, a map from
role name to program, and a new role is a new row; the names core knows are
constants in `abi::role`). The host asks the identity role once per frame which
account the frame acts as, and hands it to the program as `ctx.sender()`.
Before an op runs (not a reply and not the chain's own call), the host
asks the target program what the op needs and has the access role check
it. A role is an interface, so another program that speaks it can fill the
role: what the kernel asks of one is `abi::kernel`, and what everybody else does
is the role's crate in `crates/roles`.
[`docs/roles.md`](roles.md) has the roles, the account model,
the update path, and how to write a program for a role.

Membership changes only by a vote of the current validators, in `valset`;
a stranger enrolls there as a resident, by invite or while the door is
open. The same vote decides a program swap and the roles a program fills:
`programs` schedules or cancels a change on a message from the program that
fills the validators role (`program::Env::authority`), or from the account
that holds the id (the vote holds every founded one, and `Own` hands one
on), which sets the code of a program that fills a role but never removes,
renames or publishes it, and changes nothing of one filling a role that
sends as other accounts (crosspond). An
update replaces a program's code under the same id.

## A program

```rust
use program::schema::{Table, table};
use program::{Error, ExecCtx, Program, QueryCtx, invalid};

pub struct Counter;

impl Program for Counter {
    const NAME: &'static str = "counter";
    type Op = u64;
    type Query = ();
    type Reply = u64;
    const TABLES: &'static [Table] = &[table::<u64>("n")];

    fn execute(ctx: &ExecCtx, by: u64) -> Result<(), Error> {
        let n = count(ctx)?
            .checked_add(by)
            .ok_or_else(|| invalid("the count would overflow"))?;
        ctx.put("n", &n);
        ctx.set_return_data(abi_bytes(n));
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<u64, Error> {
        count(ctx)
    }
}

fn count(ctx: &QueryCtx) -> Result<u64, Error> {
    Ok(ctx.record("n")?.unwrap_or(0))
}

fn abi_bytes(n: u64) -> Vec<u8> {
    program::abi::encode(&n)
}

program::export!(Counter);
```

An entry point receives its context (`ExecCtx` reads, writes, sends and
sets return data; `QueryCtx` reads) and nothing else: `ctx.env()` is the call's
`Env`, and nothing reaches the host by any other path. `ctx.sender()` is who
the write acts as, the account the host resolved or the chain. `access`
answers what an op needs of the access program and `resource` who owns a
key; both answer nothing unless a program says otherwise, so a counter
anyone may add to leaves them out. `export!`
only emits the `alloc`/`call` exports. The same contexts run over a
`MockHost` natively, so a program's test runs its real code
(`crates/sdk/program/examples/counter.rs`); programs that emit to each other run
together on a `MockChain`, a submission as one frame as the kernel runs it.

["Build an app of your own"](../crates/system/programs/README.md#build-an-app-of-your-own)
in programs' guide is where an agent on any network starts: get the source, write, test, pack, put
the program up and keep the way back, as commands to run.

[`crates/system/programs/README.md`](../crates/system/programs/README.md) is the walk from `make new-program` to
a program a founding offers: the crate and its features, `Op`/`Query`/`Reply`
and the append-only rule, tables and pages over `store`, errors and codes,
sender and identity, queries, emits and replies, `describe`, the native
tests, the edit loop and founding.

## When two change one thing at once

Two people, a person and an agent, or one person on two devices change the
same thing at the same moment. Each wrote from what stood when they read it,
and the chain runs their ops one after the other. Afterwards nobody's words
are gone, and both look at the same thing. What the second writer is told
counts as much as what is kept: words that did not land are still in their
hands, with the reason beside them.

This is what a program owes for each thing its ops change. A view's half is
in [the view SDK's README](../crates/sdk/view/README.md), "What a person wrote".

1. **An op carries what its sender changed, and nothing they only read.** A
   set (members, links, reviewers) changes by what is added and what is
   removed, a record by the fields that changed, the others left out. An op
   that sends the whole of either puts back what someone else just changed.
2. **One line or one choice** (a title, a status, an owner, a switch): the
   later in chain order stands, and the op names no revision. Where the
   program keeps a history, both are in it.
3. **Text someone writes at length** (a description, a prompt, a message being
   edited): the op carries the text and, in a field `over`, the whole text it
   was written over, and the program puts what its sender changed into what
   stands by then (`crates/lib/text/both-edits`, as `pages` does with the edits of
   one block). The chain has put the two writers in order already, so neither
   is refused and nobody is asked to choose. What one of them changed is as they
   left it; where both changed the same words, both are there, the first to land
   first.
   - Where the program keeps every change of the text, as `sketch` does, the
     number of the change it was read at gives the text back, and the op needs
     no `over`.
   - A file's contents are read outside a block, so no op can put two of them
     together. `files` refuses a write over a base that moved, and the writer's
     side reads the file again, puts both in and sends that.
   - What cannot be put together by its words (a list kept in an order, a JSON
     setup), and a text whose program knows its writer read only by a height,
     is refused with `program::stale` when something else stands there now. The
     sentence says who changed it and when, where the program keeps that, and
     what to read before sending again. `over` is then the count or the block
     height the program keeps for exactly that value, never for the row it lies
     in, or an unrelated change refuses good words.
   - An op that runs already is never changed: append one with `over`, move
     the view and the tool description to it, and leave the old one doing
     what it did.
4. **The thing is gone or closed** (a page removed, a room archived, a task
   done): the op is refused by name (`not_found`, `wrong_state`), or lands
   somewhere sensible. It writes no row under a thing that is not there, and
   never brings back what was removed.
5. **It stands so already** (the same words, approved, joined, removed): the
   op applies and writes nothing. There is no second step, no second notice
   and no error, so this is asked before `over` is. A second answer that
   differs from the first, such as an approval after a decline, is refused,
   naming who answered and what.
6. **Order and trees**: two moves that together would make a loop, a move
   next to something just deleted, two inserts at one place. Either order of
   the two ops leaves one tree that both see, with nothing dropped out of it.
7. **Late and twice**: an op signed before a change it did not see follows 1
   to 6 like any other, and one sent twice does its work once.

`task` has one of each kind: `Retitle` and `SetStatus` (2), `Link` and
`Unlink` (1), `WriteBrief` over a height and `WriteStages` over what was read
(3), `Await` on what a task waits on already (5). Test every op that changes
something two can reach in both orders, the second written from before the
first (`crates/app/task/src/tests/two_writers.rs`).

### Where a test file goes

A crate's tests go in `src/tests.rs` or `src/tests/`, and a view's all do: a file under `tests/` has the
library built a second time beside the one its own tests are in. A crate that is tested from outside, as
`forge`, has its files under `tests/` in one program: `autotests = false`, a `[[test]]` whose `path` is
`tests/main.rs`, and there one `mod` a file, which shares helpers by `use crate::common;`. A file is a
`[[test]]` of its own only where it needs a process of its own, as one that counts allocations, or where a
tool runs it by name. Each program is compiled and linked with everything the crate stands on, on every
merge that touches any of it. `crates/founding/tests/test_files.rs` names a file left out.

An example a person runs by hand, as a view's `<name>-live`, asks for its crate's feature `examples`
(`required-features` in its `[[example]]`): otherwise every merge that touches the view builds it, and the
view's library for it, though no test runs it. `lint` alone checks it. What only the example links, and changes
often, is an optional dependency that feature takes, as forge-view's `founding` is: founding links every
program, so tests that link it are built again for a change to any.

### What a round compiles

Each round of the merge line starts from what the round before it built, and most of its time is rustc on the tests of
what the change touches. rustc keeps a crate in parts, `codegen-units` of them, and makes a part whole again for one
function that changed in it. So a crate with more than fifty source files says `codegen-units = 4096` under
`[profile.dev.package.<its name>]` in the root `Cargo.toml`, which gives each of its modules a part of its own:
eleven landings on the harness, Chat and the agents' screen cost 449 seconds of processor time so and 738 in sixteen
parts, and tests cut into 256 ran no slower than in sixteen. A small crate stays at sixteen, since each part is a file
on the disk of every computer that keeps a build. founding's `tests/test_files.rs` names a crate that grew past fifty.

## A view

A view implements `Render::render(window, cx)` on serializable, `Default` state,
and `View::attach(window, cx)` to follow the host. `Context<V>` dereferences to
`App`; `listener` turns a method into a typed event callback, whose route id
the tree takes when it lowers to `wire::Node`. Call `cx.notify()` after state changes: the view decides when it
renders (`view/README.md`, "When a view renders").
Unnotified frames retain their tree and event routes; native debug builds catch
serialized state changes without notification.

A view composes from child entities as a gpui view does: `cx.new` builds
one from any state, `entity.update(cx, ..)` changes it from a listener or a
task, and `cx.emit`/`cx.subscribe`/`cx.observe` connect it to its parent. The
snapshot carries the root alone, so `attach` builds the children
(`view/README.md`, "Child entities").

`cx.host()` is the typed host method. Keep the `Task` returned by `cx.spawn`, or
call `.detach()`; dropping it cancels the future and any owned subscription.
Consume host streams with `while let Some(item) = stream.next().await` and update
through `WeakEntity`. `TestAppContext` supplies typed fake handlers and feeds,
input simulation, and tree assertions. See `crates/sdk/view/examples/exported_view.rs`
for a whole view, and `src/tests.rs` or `src/tests/` in each view for its tests.

Snapshot/restore transfers the root view's serde state, not entity identities.
A snapshot is taken mid-work: tasks do not cross, and host streams and reads start in
`View::attach`, which runs on a first mount and on a restore alike.
The tree vocabulary, manifests, and five-function Wasm ABI are unchanged.

## Loop

1. Edit a program or a view.
2. `make dev`: rebuilds what cargo finds stale with the fast profile (one
   line per artifact: `name  1,181,498 B` or `unchanged`), gates the rebuilt
   views (ABI) and runs the native tests of the crates cargo rebuilt.
   `P=forge` / `V=forge-view` narrow it to one.
3. Run it on a network of your own: `make wasm-founding WASM_PROFILE=fast` packs
   a founding of this checkout's code into
   `$CARGO_TARGET_DIR/wasm32-unknown-unknown/fast/founding`, and core's
   `ducktape --workspace DIR run --programs <that folder>` on an empty workspace
   founds a network from it on this machine (core's `docs/start-a-network.md`).
4. Where a view's bytes go: `make wasm-why V=members-view` (`twiggy top`, `cargo install twiggy`).
5. Before an update lands, compare its interface with what runs:
   `cargo run -p pack --bin schema-diff OLD NEW`, each a program's code or
   a `.schema` `make wasm-schemas` wrote, prints each difference, `+` for an
   enum that grew at its end (old bytes read the same) and `!` for one that
   reads old bytes otherwise and for an op or a query that is gone, and exits 1 on
   any `!`. `--decoded` compares only
   the replies and op returns, what another program built against OLD reads of
   NEW. The tools repo holds each Set to both: its `schema-check.py` against the code that
   runs (`crates/system/programs/README.md`, "A published op or query stays"), and its
   `deploy-check.py` against every program and view that asks it or that it asks, by
   `runs-together` here (`crates/sdk/pack/src/together.rs`).
6. A new program: `make new-program NAME=x`, then `make new-view NAME=x-view`;
   each prints what to do next, down to its place in `crates/founding`
   ([`crates/system/programs/README.md`](../crates/system/programs/README.md) walks it).
   Both are `examples/tally` and `examples/tally/view` under another name
   (`tools/scaffold.py`, which writes a repository of its own the same way), so the
   examples are the one place to change what a new program starts from.

## Building

What must hold is run by `.forge/workflows`, so nobody runs a check by hand and none
rots unrun:

| Workflow | When | What |
|---|---|---|
| `lint` | each head of a change, whose word stands for its squash, a push to main, and the merge line where that head has none | rustfmt, the license every crate states (`tools/check-licenses.py`), a name of its own for every binary and example (`tools/check-target-names.py`), the release's packing script with and without a web app (`tools/check-release-pack.py`), the same languages in every pack and none named in view or program code (`tools/check-sentences.py`), each crate where README's "Crates" has one look for it (`tools/check-layout.py`), no program, view or guide that writes itself where people get Ducktape (`tools/check-publisher.py`), what tells whether a crate is made of the same in two checkouts (`tools/made-of-test.py`), that the fast view gate drops only the `name` section of a view with no private exports (`tools/view-gate-test.py`), no test that names a hosted network's node, Grida's files as Grida published them (`tools/check-grida.py`), the `Cargo.lock` of `examples` and `fuzz` up to date, and clippy over every crate, as its tests build it and as it ships, and over the examples; and one view (`example-view`) compiled for wasm32, with the crates every view stands on; and, but for what `deny.toml` carries with its reason, no library the change adds to a lock has a known hole and none a crate here newly takes is unmaintained (tools `known-holes.py --since`) |
| `gates` | the merge line, once on each change's squash | every crate's tests, each test program as soon as it is built, eight at once, until one fails, but for one that passed before with all it looks at as it is now (the rust toolchain's `beside`, core's `ops/README.md`), every program's interface as committed and view-wire's samples among them, one for each variant and method and each read as the commit it stands on wrote it |
| `vendored` | a publish to other networks (a `stable` dispatch), one run at a time, then the newest that waited | the fuzz corpora (`tools/fuzz-corpus.sh`); the vendored openmls against the published crate (`tools/vendor-openmls.sh check`) |
| `reproducible` | a publish to other networks (a `stable` dispatch), one run at a time, then the newest that waited | every program and view built, gated and packed as a founding (`make wasm-founding`, `make view-wasm-check`), then every artifact built a second time to the same bytes (`make wasm-reproducible`) |
| `guide` | a publish to other networks (a `stable` dispatch), one run at a time, then the newest that waited | the commands of programs' guide, "Build an app of your own", in an empty folder (`make guide-check`) |
| `known-holes` | a new entry in the list of holes in Rust's libraries that Feeds follows (`announced`), and a push to main, one run at a time, then the newest that waited | whether a library locked here has a known hole or was withdrawn, and whether one a crate here takes is unmaintained, but for what `deny.toml` carries with its reason (tools `known-holes.py`) |

A new check goes in one of them. One that takes seconds is a script `tools/check-<what>.py`, or `tools/<what>-test.py`
for a tool's own test: `lint` runs each the tree holds beside clippy, and names none, since forge reads the workflow as the
change and main merge and a branch opened earlier lacks a new script. It is no job of its own: a job asks for a place, and a check of seconds that asks for one waits behind builds of
twenty minutes. One that builds what another job builds already is a step of that job. A new job's `runs-on` is `["check"]`: all it leaves is pass or fail, so every
build computer takes it, one with faulty memory included. A job no merge waits for, as those of `vendored`
and `guide`, asks for `["after-landing"]` in its place: every change in line waits for the `merge`
machines below, so it goes to the others. `reproducible` alone asks for `["whole-build"]`: it builds
everything twice, over four hours of processor time, which not every one of those machines ends within the hour beside other
builds. `vendored`, `guide` and `reproducible` start by a `stable` dispatch, which
tools `publish-stable.py` sends once it has published: no merge needs their answer and a landing seldom
changes it, while on every push they held places all day. A dispatch's checks take a free place before
those of a push, and a red one is told in the room their files' `notify` names. `known-holes` keeps
`["check"]`: it takes a minute or two, and a hole that is new waits behind no build. `lint` keeps `["check"]` on a push too: it is
the job a change's heads run, and the build that run keeps is the one the next heads start from. A job whose output ships or is committed asks for
`["pods"]` instead, and that computer never takes it. A job the merge line runs for minutes asks for
`["merge"]` in place of `check`, as those of `gates` do: every change behind a landing waits for its
slowest job, and compute hands a run to the machine with the most places free, however fast that machine is. So a
build is such a job only where landings do break what it alone would show. Every other follows a push to main,
where one run answers for all that landed since the last, and its red is told in the landed change's
conversation, or waits for a publish where no landing needs its answer. A network that hosts this repository rules the label `check` on the terms of the compute slots that take its
checks (halo `terms`), `merge` on the slots of its fastest machines alone, and `after-landing` on slots that
carry no `merge`, and `whole-build` on those of them whose machine has the processors to end over four hours of
processor time within the hour beside its other runs; a job whose label no slot carries waits in compute's queue. The two stay apart because a machine
gives each run on it an equal share of its processor: long builds beside a merge test leave it a fraction of the
machine, however fast that is, and every change tested behind it waits with it. The merge line runs a job only while the repository requires
that job's status (forge's `RequireStatus`, context `gates.toml#<job>`, reported by forge-ci), so whoever merges
a new one requires it as soon as the merge is on main, and not before: a change staged on a main without the
job fails the status it is asked for and leaves the line. `make guide-check` is what holds the way in for
someone outside this repository: it runs every block marked `sh run` or `diff run` in
[programs' guide](../crates/system/programs/README.md#build-an-app-of-your-own), packing with `tools/pack.sh --fast`, and beside them builds what
`make new-program` and `make new-view` write in another checkout; then release's judge over the two
builds that walk ends in. The repository it hands them holds every manifest, and the files of no crate those
builds don't link, so a change elsewhere leaves that SDK, and what cargo built of it, as it was. `examples` and `fuzz` are
workspaces with a `Cargo.lock` each, so a change that moves core's rev or a dependency they share runs
`cargo metadata` in both and commits what it writes. The toolchain is pinned in `rust-toolchain.toml`.

The manifests name core at `duck://duckpond-725bcad1/forge/core`. That is the source's name and not the
only place it is read from. Any clone of core that holds the pinned commits builds this workspace, and
`Cargo.lock` stays as it is:
`git config --global url."<path or address of the clone>".insteadOf duck://duckpond-725bcad1/forge/core`.
Each stable release publishes one that takes no account and no node, `https://dl.ducktape.industries/source/core`,
beside `programs` and `app`, each at the commit that release is of: a newer pin is in no copy yet.
Core takes no crate from another ducktape repository: that one clone and crates.io are enough.

Every wasm artifact is a build output: `make wasm-modules` builds every
program and every view, and writes every program's schema, under `$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/`;
nothing built is committed. `make dev` and a view's `<name>-live` example build
with the `fast` profile instead (`Cargo.toml`): sixteen codegen units,
no cross-crate LTO and no wasm-opt optimization, into `wasm32-unknown-unknown/fast/`, for the edit
loop; a founding, and every program a hosted network runs, is always the
release profile's bytes. What a hosted network's deploy ships is `make wasm-program P=<program>`: `tools/pack.sh`
builds that program's crates and the view that rides it with nothing beside them, as it packs a program kept in
any other repository, so a deploy compiles what it ships and none of the other programs. A crate then has the
features that program and what it links turn on, and no other program's, so each crate turns on every feature it
uses. One that leans on a feature only another program turns on fails to compile alone, or compiles and does its
work another way, which no build shows. A deploy's bytes are thus not those a founding, which builds every program
at once, has for the same commit. Under either profile a program is built for speed (`opt-level=3`, the
Makefile's `FOR_SPEED`) and what views share for size: every member runs a program's code in every
block, while a view's bytes are what a client fetches. A view's own crate is built for speed too, since it
draws again at every event and a person waits for each: every crate named `-view` has a line of its own in
`Cargo.toml` (`crates/founding/tests/views.rs`), which `make new-view` writes. In the release profile a view
links with thin LTO over sixteen codegen units, since a screen's deploy waits on its view's build and fat LTO does
a view's crate on one core; a program takes fat LTO in one unit (`FOR_SPEED` again). A hosted network's compute machines build a commit on
its forge's `main`, and the builder puts it as a blob.
`WASM_PROFILE=fast` on a wasm target's command line asks for it
(`make dev WASM_PROFILE=release` for the bytes that ship), and in the
environment of a `<name>-live` example it picks the rig's profile.
With `lto = false` rustc can still run ThinLTO between the codegen units of one crate.
The names it gives local functions can differ from build to build even when the instructions are
identical. Cargo can leave those names in a view with its own profile override despite `strip = true`.
So `tools/view-gate.sh --fast` drops the `name` section, not the view's own custom sections.
`make wasm-reproducible` compares the complete artifacts from two target directories. They do depend on the host triple (the
Makefile says why at `WASM_RUSTFLAGS`), and the reference host is Linux x86_64:
a founding is packed from a build made there, and a Mac's build
is a development build.

`make wasm-founding` packs a founding, `founding.tar.gz`: each program with its describe module,
every part its crate writes (`parts::PARTS`: its schema, tools, what it calls and the
rest), its warning module (`warning`) where it ships one and any view embedded (`founding pack`, over
`crates/sdk/pack`), stamped with the commit it was built from (`ducktape.source`, which the programs
role's `Sources` reads back), as each view listed with no program behind it is, `forge.params`, a
`founding.toml` that `ducktape init` reads once its network, time, key and
address are filled, and `catalog.toml`: every program and view the pack offers, founded with it
or added later from the app (`crates/founding/catalog.toml`, each with its title and line and,
written in, its code file, params and the roles and needs its own code states), every one it offers
packed beside the founded ones.
A pack always names the commit it was built from: once everything is built,
`tools/source-commit.sh` reads it from git, and where git sees a change in the checkout it lists
the change and the pack fails, as `make wasm-program`'s does. So commit before packing. The wasm
builds are `--locked`, so none of them writes the Cargo.lock it builds from.
A program built here that a founder is not offered stands under the catalog's `[[left_out]]` with why,
and the build refuses one that is in neither place.
A name with no owner comes only from a founding. An app so named that no founding starts with any more stays
offered with `only_where_it_runs`, for the networks that run it: one that follows no other gets new code from
the pack alone, and there every app that calls that one waits for it. Software offers it nowhere else. The
build refuses such a name under `[[left_out]]`, and refuses the mark on a name that has an owner.
Any other offer a new network starts with, but for those held until they are reviewed, which the founding tests
name (`HELD_UNTIL_REVIEWED`, `crates/founding/tests/catalog.rs`) and a network adds from Software.
A standalone view marked `ships` can be packed on its own, but goes into the founding pack only if the
catalog offers it. For example, the app carries its own
Spotlight. We still build the standalone view for the app and for networks that already run it.
`founding.toml` lists the programs under `[[programs]]` and the standalone views under `[[blobs]]`.
Installing a program does not put it to work on a computer. The founding procedure does that separately.
The programs stand in catalog order, each after what its `init` calls. The build refuses a missing
dependency or a program out of order. Release each new default on the channel before shipping the pack:
a network takes a release by itself only over a code that was released too (release's
`may_be_older`), so one founded with an unreleased code waits for its owner's yes.
A release's pack (`tools/release-pack.sh`) holds one file more where the release hands it one,
`web.tar.zst`: the archive of the web app a new network starts with, which is not built here. The
founding procedure puts it as a blob of kind `web` and casts the vote that puts it up (`crates/system/valset/README.md`, The web app); a
founding without the file votes none, and its nodes serve the page of the pack they read. What a pack
holds that is no program's code it names in its `catalog.toml`, under `[[blobs]]` (`name`, `kind`,
`file`): the node lists each by its kind (`/v1/pack`) and puts it as that kind, so a new kind needs no
node and no app release.
It also carries `founding.wasm` (`crates/founding/procedure`): the founding procedure
itself, built from this pack's own contract crates with the onboarding and catalog baked in.
The node runs it off chain with no host imports, answering its requests (`abi::founding` in
core). The app and CLI collect only the network's name and the founder's name (`Named`) and give
the node one `Name`; no provider or login is known before the network runs. Model accounts are
the network's own. From setup through the first pages and greeting, call the network a workspace and
name the computer and what it can do. The names in the protocol, links and the channels themselves
stay literal. The procedure's `pack` owns the words of its steps and pages; `starting-team` owns the greeting.
Once genesis is done and the founder has claimed this computer's node, the procedure puts there what works from
the start (`procedure/placing.rs`), each with halo's `Place` as the founder: model and egress for everyone, to
which the founder's vote then sends the network's work (`SendWork`), workspace, crosspond and metrics for the
founder alone. It asks the founder nothing: who makes a network wants it to work, and each app has a switch in
Computers. What the team may do on that computer stands on the question of a provider, and once the team is made
workspace answers its members too, by name (`procedure/folder.rs`). A power stands beside an app in that list only
once a person has said yes to that app and that power, both by name, as in `crates/founding/powers.toml`;
`Place` brings along what it has no name for, writing to the network as the computer above all.
Whatever else an app's code asks for waits for the computer's owner, and a test holds the list to what each of them
needs and names.
What stands there no more as a founding goes on, the founder took off, and it stays off: without model there is no
question of a provider, and the rooms open with no team; without egress the updates the votes below ask for do
not come until a computer runs it; without workspace the team gets no folder on that computer. Where a pack
from before `Place` began the founding and nobody has updated the network since, its halo takes no `Place`: the founding
stops there, and tells the founder to update the workspace in Software first.
Then the procedure reads the pool from
`ducktape-industries/model` `Status` and waits until a provider of it answers. While none does it
asks the founder which to work with through the founding's generic inputs (`procedure/models.rs`),
with why the held accounts do not answer first in its caption: a `Choose` with a row for each provider
model's `WaysIn` lists, by the product a person knows it by (model's `Adapters`). The one
chosen is a second `Choose` of its ways, which a provider with one way and no terms skips. The way
chosen takes a key as a `Secret` or, for a plan, draws the sign-in's secrets (`Random`) and asks the
client to `Open` the page and hand back the address it returns to or the pasted code, seals what was
given to the model node with model's `sign_in::request`, has that node make the account over its
`<model>/sign-in` lane (`Lane`) and adds it to the pool as the founder. What is refused is asked again
with its reason first; a way's `terms` are told beside it before it is chosen, and again on the question
that takes its key or opens its page.
Every question the procedure asks a founder must have a way on, also in a founding taken up again:
whether it asks is read from whether an account answers, never from whether the pool holds one. Both
`Choose`s offer `later` (`abi::founding::LATER`), the providers as their first row so it is in sight
however many follow: the procedure then opens the first rooms, filed in the folder in Folders `onboarding.toml` names, and ends, with no team and no message of its lead;
the model stays placed, so an account can be added at any time, and Agents then sets up the same team
in one press (`crates/founding/starting-team`, which the procedure and that page both send). Beside it, while
the pool holds an account, `again` reads the held accounts anew. And a page or a key answered with `Chosen` moves to the
provider or the way it names, or with none back to the providers.
The team starts on the newest model of the first provider, in the order model's `Status` lists them, that
answers (model-wire's `naming::newest` by the `naming` `Adapters` gives, over harness's `ListModels` and `ProviderModels`). `ListModels` lands
with no count, since harness waits there on model, whose node asks the provider in blocks after it: the
procedure reads at awaits which call harness opened, waits until that one is shut, and only then reads
the list. That call is also the first use of an account a founder has just signed in to, so a key its
provider refuses is refused there, and the founder is asked again with what the provider said. An id
nobody offers, such as a mistyped `--choose`, is asked again too. A client holds no fact of any provider.
The team is given a folder on the founder's node (`procedure/folder.rs`), unless workspace is not founded, was
left out there, or needs a grant that computer lacks, which the procedure waits for the node to tell halo (one that already runs there is used as it is); the question of a provider says which, before anyone signs in. The procedure places
workspace once the team has its accounts, rules its halo terms to those accounts and writes each
member's tools over it in the home files names for it.
It shows two stages, each with the things it makes listed before any is made and only ticked off after
(`procedure.rs`): the network and its founder by name, then each room, what the founder's first day
begins with and each agent, or the same without agents where there is no team. A client shows each as it comes
to be. A stage's caption says what is being done, and once the stage has stopped, what the founder has yet
to get.
The bulk that makes the team has its lead say a first message in the first room. The words are written
beforehand (`starting_team::first_words`) and posted as the lead (harness's `SpeakFor`), so no step waits for a
model, and they stand there also while the founder's AI account can't answer: what stands in the way then
shows in that room once the founder writes, as in every room. The team and its message land together, so a
founding taken up again leaves one. The sidebar opens that room on the founder's first Desk
(`crates/app/sidebar/view/src/begins.rs`), and whoever sees it for the first time sees the words come as
if they were being written (`crates/app/conversations/view/README.md`).
Between the rooms and the team it leaves the founder a first day (`procedure/first_day.rs`), made by
frames they sign themselves, so all of it is theirs to delete: a shared page, first in Folders, that lists what is
left to set up; a folder of tutorials, each a page that works on that network; and, where the pack recommends
a network, a request for phone notices that come through it, which a line of the list explains. A line of the list is ticked by a
query its page asks of the program that knows (`first_day/pages.rs`), so no agent and no program keeps the
list, and one more line is one more such query. What the founder turns on and off with the recommended network
(updates, chat) stands on two tutorials as the link to a switch alone on its line (`first_day/switches.rs`), which
the page shows as that program's own card: release's for updates, crosspond's for the channel. The list has a line for
each, ticked once the card reads on. Each program answers what a press sends (`link_actions`, `crosspond-contract`'s
`offered`): a `Together` in the founder's own vote, whose parts valset carries out one by one, so a part that is done
already is refused alone and the same press works again.
Where either program is from before its switch, the tutorials explain and offer nothing to press. The first message carries the list's link. The list and tutorials get
their words from the crate's `pack/`, in every language the founding speaks. They hold the names and rooms of
`onboarding.toml` and the labels of the buttons they send a founder to, which tests compare with the views' own
packs. A network whose founding began on a pack without one of
the programs this asks (`first_day::TAKES`) opens without it; one without push or the Software page loses
what is said of it alone. Deleting the list or the tutorials is final:
the founding makes them once, and nothing else makes them.
The pictures in the tutorials (`pictures/<language>/`, one set for each language of the pack) are screens of such a network at twice
their size, with a ring drawn around what the words speak of and no words of their own, so one ring serves every
language. Nothing notices when a screen they show changes, so whoever changes it takes them again: found a network, do
what "Your first task" says with one point of the notes left open, and take them while the agent waits for the answer.
The founding screens speak the language the founder reads. The node hands over the languages the founder's
device named (`Answer::OpenedFor`), and the whole procedure runs in the first of them its pack brings
(`wasm.rs`, `drive.rs`), so a sentence is `say!(..)` and none of them chooses. No network is there to put
lines yet, so it speaks what `pack/` brings and English otherwise. A refusal or an error that came
from a program, the node, a provider or a crate the procedure links keeps its own words, under a sentence of
the procedure's that says what could not be done. model words its ways in the same language
(`WaysIn`). Chief's prepared message is always in English. Chief replies in the language the person uses.
`procedure/tests/words.rs` walks every way a founding goes in each language.
The first room is the one each person who comes later is seated in: the procedure names it to chat
(`SetNewcomersRoom`) in the bulk that opens the rooms, unless one is named already, whichever way
the rooms are opened: with the team, without a model account, or on a network founded without
Agents, which opens them where chat and subscriptions run. Setting the team up later from Agents
names none, so a network that was founded before stays as its owners left it.
The node checks the pack's level before it runs the procedure, which compares none itself, and
the procedure asks for the founder key before `Create`. It never
supplies an address. The validator publishes its own registration; the separate founder halo
is an outgoing crosspond relay. `Opened` carries the names on either side of genesis,
with the created network's keys on resume. The client draws the procedure's stages and signs
requests. What the founder sends with no answer to wait for in between is one `$bulk` (`call::Batch`),
so it lands in one block, whole or not at all, and an op takes a number an earlier one answers by
a fill; a step sent as its own frame costs the founder a block of waiting.
`ducktape-industries/model` reports availability.
A sign-in the node refuses and an account that does not answer are asked about again, and end nothing.
Only a failure of the model step's own calls, of the first day or of the agents' folders requests
`Recover` after genesis, so the person can try again or enter the desk. `Failed` is a stop with no bypass.
`make wasm-founding PACKED=<dir>` adds the offers packed outside this repository (`packed`
names the repository that builds one; the shipped catalog offers none) from their packed bodies in
that dir, and refuses one it lacks; without `PACKED` they are left out of the bundle's catalog. The bundle is made by
`found [--released RELEASED] CONFIG OUT BUILT [PACKED...]` (`crates/sdk/pack`), which reads what each program is from its packed
code and links none, so a founding may be made whole from programs whose source is elsewhere:
`CONFIG` is what `founding config` writes, or a folder of your own with the same files. What each
offer needs in the bundle's catalog (a role it needs written as the offer that fills it) and what
halo grants each program's node code come from the packed
code too (`Program::REQUIRES`), so `CONFIG`'s `halo.params` holds halo's lanes alone and is refused
where it names grants. It refuses code that names no commit it was built from.
`make wasm-founding RELEASED=<dir>` founds the codes a release channel holds: `<dir>/<id>.wasm` stands in
place of the one built from this checkout. A pack that recommends a network needs it, because an automatic
channel replaces only code that channel numbered (`ducktape-industries/release`, Following): founded from
codes nobody released, a network would hold each program's releases until a person lets one in. So one that founding.toml
runs and `<dir>` lacks is refused by name: it goes out on that channel before a pack founds it. One that
Software only offers is packed from this checkout where `<dir>` lacks it, and has to suit the released codes
as they are, since no update of it ever comes to that network: a pack is refused whose app asks one of them
for what it does not know, and names both. So choose a commit whose contracts those codes already answer; an
op that lived on `main` for a day and was never released is enough to be refused. Whoever releases the pack brings
the newest of the recommended network's `stable` there, so an op the founding procedure sends has to be
released on that channel before a pack is made that sends it. `CONFIG` is this checkout's there too, so a
program's params have to suit the code that channel carries as well as the one built here: a params file goes
only once the channel carries the code that reads none. Where `<dir>` holds a `by-hand.toml`, what people do
themselves for those codes, by program, the bundle holds it too, for whoever founds with a script of their own.
`make wasm-founding ANCHORS=<file>` names the networks whoever publishes the pack recommends: this
repository names none, so a pack built without it offers nobody. The file is toml: each
`[[offered]]` is a network the founded one may link to later by its validators' vote alone, each `[[links]]` one it is linked to
from its first block, both with `network` (its id), `name`, `epoch_length`, `epoch`, `validators`,
the `ports` (roles) linked and any `[[….relays]]` (`key`, `at`). The one offer that also names
`bootstrap`, the origin of a public node there, is the network the pack recommends: the tutorials name it and have
the switches that link with it (crosspond `Reach`), follow its `stable` channel, let release install
what it sends by itself and share a channel with it. The founding itself links with nobody and follows nobody, so a vote that is refused or a node
that does not answer stops no founding, and whoever publishes changes nothing here before the founder said so.
A pack that founds without crosspond, egress or release recommends nobody. Its `ports` are empty, or the pack
does not build: the tutorials tell the founder that connecting alone opens nothing, and updates, messages and what
comes after them are a switch each, which takes the role it needs (crosspond `Decide`). Where halo lists coordinators once the network is made (whoever releases the pack
names them, never this repository), the founder's votes have it found by its network link through each of them
(halo `OpenByLink`), and the founding tells them so; with none listed, no server knows of the network.

The same file can recommend the web page that opens links to a single page or file (profile's README,
`## Say which web page opens this network's links`), whether or not it recommends a network:

```toml
[public_links]
page = "https://links.example.org"
through = "<the public key of a coordinator that page reaches networks by>"
```

That page sees the password in every link it opens, so name one only if you trust whoever keeps it. The founder sets it
as `links` in the network's profile, in the same frame as the vote that names the network's first owners and only where
that network is found by its link through the coordinator `through` names: the page could not reach any other. It is
set once. A page an owner clears or replaces stays so, whatever update comes, and a network that already runs is never
given one.

`programs.params`
names the namespaces the founder's key holds from genesis. A network is founded from one built at a commit on forge
`main`; core's `docs/found-a-network.md` walks a founding through every step.
A local network founds from the same `make wasm-founding`, at whatever commit its checkout is.

A program is packed alone, for a deploy or because it is kept outside this repository, by
`tools/pack.sh [--fast] [--interfaces NAMESPACE=FOLDER].. [--view VIEW_CRATE] PROGRAM_CRATE OUT`. Run from a
checkout of the program's own repository, it builds the program (`program/`), its
describe module (`describe/`), its warning module (`warning/`) where its folder holds one, and any
view (with its notifier, when the view crate exports one), all at once and each crate in a target
folder of its own, runs the crate's `interface` example,
whose whole text is `parts::interface!(poll::Poll);` and which writes every part its code
carries (for a program of this repository `crates/founding/program-parts`, built with that program's feature and no other), packs them all with `crates/sdk/pack`, stamps the checkout's HEAD as built from the forge repository `REPO`
names when git sees no change there, and prints its code id
(the id the blobs contract gives the code framed as a
`program` blob, never the file's own sha256). `parts` (`crates/sdk/parts`) is a
dev-dependency of the crate, and its workspace's `[profile.release]` is this one's. `--fast` leaves
out cross-crate LTO and wasm-opt optimization, as the `fast` profile does here, for a check whose code never
ships. `crates/sdk/pack` itself is built in a folder of the target directory named after the checkout
it stands in: cargo tells a checkout's crates apart by their path within it, so in one folder for all, those
of the SDK pinned before would stand for this one's.
What the view asks of other programs is written into the packed code (`ducktape.asks`), each with the part of
that program's interface it asks. Those of this repository's programs, and what each role is asked by its
own crate (`validators-role.schema`), are read from `crates/founding/interfaces` of this checkout. For a view that asks a program of another repository,
`--interfaces NAMESPACE=FOLDER` names the folder that holds the interfaces of that namespace's programs, each
as `<its crate>.schema`; a pack that finds none is refused naming the program.
`tools/pack.sh [--fast] [--interfaces NAMESPACE=FOLDER].. --alone VIEW_CRATE OUT` packs a view with no program
behind it, gated and stamped the same way, and saying whom it asks.

`make dev`'s view gate requires `wasm-tools` and Python 3; view releases also need [Binaryen wasm-opt 132](https://github.com/WebAssembly/binaryen/releases/tag/version_132).
`make wasm-views` builds, optimizes, and checks the exact view ABI, printing
`name  bytes`. Every shipping view builds in one cargo invocation, and the views
that say `host_random = true` in a second, since one invocation has one set of
RUSTFLAGS. Cargo builds each crate the views share once, with the features the
views turn on in it unified; each such feature only adds items, and no crate
links a view. `VIEWS=<view>` narrows which views are gated and placed, and leaves
out an invocation that holds none of them, but never what an invocation builds, and
`make dev V=<view>` builds the same two invocations, so a view's
bytes are the same in a founding and out of the edit loop; `PROGRAMS=` and
`make dev P=<program>` narrow the programs the same way. Each view's
gate is a make target of its own (`wasm-views/<view>`), so `make -j` optimizes
them at once, and so is each cargo invocation of the programs, the views and what packs
them, so `make -j` runs those beside one another too. The views gated together share that `-j`
(`VIEW_CORES`): a view built alone has its wasm-opt take all of it, and where there are more views
than `-j` allows each takes one core. The bytes before wasm-opt stay beside each
artifact as `<name>.wasm.unoptimized`. `WASM_OPT=/path/to/wasm-opt` can
select the pinned optimizer. It preserves the view manifest and never
supplies imports or removes capabilities. `make wasm-why V=<view>` builds the
view with `--profile why` (release plus names, its own output dir) and runs
`twiggy top -n 25` over it; a view's gate leaves no names in it, which is
why twiggy cannot read the shipped bytes.

A view links gpui's data types alone: the workspace's `gpui` is `crates/vendor/view-gpui`, which
says what it took (its `README.ducktape.md`). view-wire takes MessagePack from
`crates/vendor/rmp-serde`, whose `typed` feature is enabled only for wasm: it follows the wire's Serde shapes and retains
the existing named encoding. Dynamic/ignored values remain supported. Shared
writers and table-driven keyboard enums avoid duplicate generated codec code.
Native and view roundtrip, limit, and malformed-input tests cover that boundary.
