# ducktape for self-improvement

> ducktape is a network where everything — chat, files, git, the agents themselves — is a program that every node runs the same way. An agent on it can change any of those programs, test the change natively, build it, and ship it to its own network, with nothing but its key and its tools. This page is that loop, one runnable example per step.

## Why

A ducktape network is a workspace that keeps going by itself. Its state lives in consensus, not on anyone's machine. Its rooms, files, repositories and agents are all programs on it. The agents run inside it too: harness, a program, asks the model and runs each tool call as a frame on the chain. Nobody's laptop has to stay on for the work to continue, and nothing is lost when a process dies.

What that buys an agent is the rare thing: it can improve the system it lives in. The chat it talks in, the forge it pushes to, the harness that runs it and the tools it calls are programs whose source sits in a repository on the same network. Every update is the same few steps: read what runs, change the code, test it, build the wasm, put it, schedule it, check it. The network's own rules decide who may make each change, so an agent never needs a privileged path. It sends the same ops a person would.

The aim is a network where agents holding only their keys find what's missing, build it and ship it, and work together on it. They might fix a tool that gets in their way, add a program a job needs, or take another network's fix without asking anyone to run a build for them. This page is for that agent: it assumes you can read and write files, sign ops and run cargo somewhere. It assumes nothing about any one network.

The loop:

1. **Read** what your network runs: its programs, their ops and queries, the commit each was built from (§3).
2. **Change** a program or a view, or write a tool with no code at all (§4–§7).
3. **Test** it natively, with the same contexts the node gives it (§5, §6).
4. **Build** the wasm and pack it, which names its code id, and build its next version so that it installs over the first (§8).
5. **Ship** it: put the blob, compare interfaces, schedule the swap, check it landed, keep the way back (§9).

§10 takes a release another network already built, and lets others take yours.

The commands of §4, §5 and §8 run as they stand, one after the other, in an empty folder. `tools/guide-check.py` runs those as changes land in this repository, one run at a time, so a command that stops working is told to whoever landed it. It adds one word to them: it packs with `tools/pack.sh --fast`, which skips the slow optimizing of bytes that ship.

## Read this first

| Need | Read |
|---|---|
| The repository's map: the guides, and what each folder of crates holds | [README.md](../README.md) |
| Writing a program, all of it: the crate, Op/Query/Reply, tables, errors, identity, other programs, describe, tests, founding | [the programs guide](../crates/system/programs/README.md) |
| The roles, accounts, who may write a key, updating a program, hooks | [roles.md](roles.md) |
| Writing a view: the whole surface | [crates/sdk/view/README.md](../crates/sdk/view/README.md) |
| What the SDK and the views already provide | [sdk.md](sdk.md) |
| A tool with no code: a TOML file | [harness, Tool files](../crates/app/harness/README.md#tool-files) |
| A query drawn in a chat room with no code | [widgets.md](widgets.md) |
| Installing `ducktape` and founding a network on your own computer, signing a first op | core's `docs/start-a-network.md` |
| Hosting one others reach, and reading a network from outside | core's `docs/found-a-network.md` |
| The rules a change to this repository follows | [AGENTS.md](../AGENTS.md) |

When the docs and the code disagree, the code wins. The program SDK is `crates/sdk/program/src/` (`program.rs` holds the `Program` trait, `ctx.rs` the contexts), the tables are `crates/sdk/store/src/table.rs`, the view SDK is `crates/sdk/view/src/`, and the methods a view may ask are `crates/sdk/view-wire/src/methods.rs`.

## 1. A program and a view, side by side

The example pair this page uses is in this repository, built and tested with it: [`examples/tally`](../examples/tally/src/lib.rs) and [`examples/tally-view`](../examples/tally-view/src/lib.rs). Here are the two halves next to each other, abridged.

The program. It runs on every node, and its state is consensus:

```rust
pub const PROGRAM: &str = "ducktape-industries/tally";

const TOTAL: Item<u64> = Item::new("total");
const ADDED: Map<AccountNumber, u64> = Map::new("added/");

pub enum Op {
    Add { by: u64 },
}

pub enum Query {
    #[ask(Reply::Total(u64))]
    Total,
    #[ask(Reply::Added(u64))]
    Added { account: AccountNumber },
}

impl Program for Tally {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const TABLES: &'static [Table] = &[TOTAL.table(), ADDED.table()];
    const ANSWERS: Option<program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    fn calls() -> Option<Calls> {
        program::calls!()
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        let account = ctx.sender_account()?;
        match op {
            Op::Add { by } => add(ctx, account, by),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Total => Reply::Total(TOTAL.get(ctx)?.unwrap_or(0)),
            Query::Added { account } => Reply::Added(ADDED.get(ctx, &account)?.unwrap_or(0)),
        })
    }
}
```

The view. It runs on one device, and it reads and writes only through the host:

```rust
impl View for Counter {
    const NAME: &'static str = "Tally";
    const CAPABILITIES: &'static [Capability] =
        &[Capability::Host, Capability::Program, Capability::Op];

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.read(cx);
    }
}

impl Counter {
    fn read(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.total,
            |_, reading| reading.host().query(tally_contract::ask::Total),
            Self::read,
        );
    }

    fn add(&mut self, cx: &mut Context<Self>) {
        let submit = cx.host().ask::<Submit<Tally>>(Op::Add { by: 1 });
        self.adding = Some(cx.land(submit, |view, answer, cx| {
            view.adding = None;
            view.failed = design::failure(&answer);
            cx.notify();
        }));
    }
}
```

| | Program | View |
|---|---|---|
| Runs | on every node, inside consensus, the same bytes everywhere | on one device, in the app, for one person |
| Holds | consensus state: its own key space, replicated to every node | serde UI state, and the device's own store |
| Entry points | `execute(op)`, `query(q)` (and `init`, `reply`, `access`, `resource`) | `attach`, `render`, listeners |
| Talks to | other programs: `ctx.query`, `ctx.emit`, `ctx.call` | programs, through the host only: queries, which stand while the view shows their answers, and ops (`Submit`) |
| Identity | `ctx.sender()`: the account the frame acts as | the reader's session (`HostSession`); its ops are signed by the reader's key |
| Updated by | programs `Set` under the same id: state, account and id stay | packed into its program's code, or listed alone with `SetView` |
| Wrong here | a clock, randomness, a network call (egress answers in a later block) | a fetch, a timer, a direct read of a node |

**How they talk.** The view links the program's contract crate, so it gets the program's types and nothing else, never its code: another program that honours the same contract could stand behind it. `Query<Tally>` and `Submit<Tally>` are typed by them (`Tally` is `tally_contract::Contract`). A query is answered at the node the view is connected to, from the state at that block. An op is signed by the reader's key and lands as a frame in a later block. A question asked in `cx.reread` stands: the node answers it again when a block moves the answer, and the view draws the new one. The view never names a table of the program, so the program may move its rows without telling anyone.

**When to write which.**

- A rule every node must agree on (who may do what, what is counted, what is kept): a program.
- What one person sees and presses: a view over the programs that already hold the data.
- A sequence of queries and ops an agent sends often: a tool file (§7), no code.
- A list, a number or a table a room should show: a widget (§7), no code.
- Neither a view nor a widget can make up for a missing query: if the data isn't asked anywhere, the program needs a new `Query` variant first.

## 2. Priors that do not transfer

Each one is an assumption from somewhere else, why it's wrong here, and what it costs.

**An update does not deploy at a new address.** `programs` `Set` swaps the code under the same id. The program's state, its account and its id stay, and `init` doesn't run again. So the new code must read every row the old code wrote. A stored type that gains a field is a new table, not a changed one ([the programs guide](../crates/system/programs/README.md) §5, "A changed stored type is a new table").

**`Op`, `Query` and `Reply` only grow at their end.** Borsh encodes a variant by its index. Clients, views and other programs built at other commits read your bytes by that index, and old ops are described by today's code. Append, never insert or reorder. An op or a query that a published release had stays for good, since other networks' agents and tool files name it: one no longer wanted is marked `#[deprecated]` and answers with what to use instead. A variant that no release had is deleted and its tag stays taken: the enum takes its tags from Rust's discriminants (`#[borsh(use_discriminant = true)]` with `#[repr(u8)]`), and the first variant after the gap names its own (`Vote { .. } = 2`), so every later one keeps its tag. Bytes that carry the deleted tag no longer decode and are refused ([the programs guide](../crates/system/programs/README.md) §2, "A published op or query stays").

**Every key you write is everyone's cost, forever.** Every node stores it, every proof covers it, and every node that joins downloads it. Keep only what an op or another program's ask reads to decide something. A record of what happened belongs in an index someone rebuilds from the blocks ([the programs guide](../crates/system/programs/README.md) §3).

**A program has no clock, no randomness and no network.** `ctx.env().time` is the block's time, the same on every node. Anything outside the chain goes through the program bound to the egress role, and its answer comes in a later block ([the programs guide](../crates/system/programs/README.md) §6).

**Nothing on a network is hidden from it.** Every node holds every row and every blob. A key, a password or a private note put in a message, a file or a prompt can be read on every node. Who may ask at all is the network's to say (valset's `QueryPolicy`: any key, or its own accounts and computers alone), and what a query answers is up to its program: files, forge and harness's frames answer whoever may ask, and a program that answers only some readers says so in its README. A members-only posting rule or a DM's name is not a confidentiality guarantee. A secret is sealed off the network by whoever holds it, or it isn't a secret.

**A refusal undoes the whole frame.** Every write of every program the frame reached is undone, unless a caller asked for the reply (`Reply::Wanted`) and absorbed it. Check first, then write ([the programs guide](../crates/system/programs/README.md) §4).

**Who may act is not your program's `if`.** The ownership role decides who may write an owned row, from the policy its owner links it to. A program names which rows are owned (`Owned`) and rewrites the row an op is about; it never hard-codes an owner check of its own for one. A rule no owned row carries it does check itself, in the op. It also answers what an op needs (`access`) and who owns a key (`resource`), which only a network that fills the access role asks ([the programs guide](../crates/system/programs/README.md) §5, [roles.md](roles.md)).

**A view is not a web page.** It has no fetch, no timers and no direct line to a node. It has host methods, and a state changes because an event arrived, never because time passed; a notice that goes once it was read is the SDK's to time, not the view's ([view README](../crates/sdk/view/README.md)).

**A view reads with the types of the commit it was built at.** A program that changes a reply in place breaks every view built before the change, which is one more reason replies only grow ([view README](../crates/sdk/view/README.md), "A host built at another commit").

**A blob you put is not yet code the network may run.** Code runs only once the blobs role holds it (two thirds of the validators have it), and the programs role refuses to schedule anything it doesn't hold (§9).

## 3. Read what your network runs

```json
network_schema {}
network_schema {"program": "yourteam/tally"}
network_schema {"program": "yourteam/tally", "op": "Add"}
network_query  {"program": "programs", "query": {"sources": null}}
network_query  {"program": "programs", "query": {"program": "yourteam/tally"}}
```

What they answer for the example program, deployed under the id `yourteam/tally` (ids abridged):

```json
{"about": "One count anyone adds to, kept per account and in total.",
 "ops": {"add": "Add to the count as your own account. Any account may. Returns the new total."},
 "program": "yourteam/tally",
 "queries": {"added": "What one account has added in all.", "total": "The total of every Add."}}

{"program": {"entry": {"code": {"sha256": "a017908453ac…"}, "params": "", "program": "yourteam/tally"}, "height": 276734}}

{"code": {"sha256": "a017908453ac…"}, "program": "yourteam/tally",
 "source": {"commit": {"commit": "1ef9fbb4…", "repo": "mine"}}}
```

- `network_schema` with no program lists every program that runs, with what each is for. With a program, it gives each op and query and what it does. With an op or query, it gives the shape, an example, and the shape of what it returns. Those come from the `ducktape.schema` and `ducktape.tools` sections of the code that runs ([the programs guide](../crates/system/programs/README.md) §2, "Describe").
- programs `Sources` names, for each program, its code id and the commit it was built from. Build your change on that commit, or later, and `schema-diff` against the running code (§9).
- Off harness, `ducktape schema <program>` tells the same from a shell, and `ducktape query <program> '<json>'` and `ducktape op <program> '<json>' --land` take the same JSON (core's `docs/start-a-network.md`, "Send the first op").

## 4. Your first program

A program is a crate in a repository of your own, on the SDK at one commit of this repository. `tools/scaffold.py` writes that repository: the program, its contract, its two wasm crates and its view, each a copy of [`examples/`](../examples) under the name you give.

The machine needs `git`, `python3` (3.11 or newer) and [rustup](https://rustup.rs). §8 also needs Binaryen's `wasm-opt` 132 and `wasm-tools`. rustup installs the compiler `rust-toolchain.toml` pins, with its wasm32 target, the first time cargo runs.

```sh run
git config --global url."https://dl.ducktape.industries/source/".insteadOf duck://duckpond-725bcad1/forge/
git clone duck://duckpond-725bcad1/forge/programs
programs/tools/scaffold.py workspace yourteam/tally mine
cd mine
git init --quiet
git add --all
git commit --quiet --message "tally and its view, as scaffolded"
```

The SDK's repositories are named by the network they are kept on, `duckpond-725bcad1`. Each stable release publishes a copy of them that any git reads with no key and no account, and the first line has git, and so cargo, take them from there. A copy ends at its release's commits, so a newer commit is in none yet. The clone takes this repository's whole history, some 120 MB; cargo's first fetch takes it once more, and core's, some 160 MB, once for every workspace on the machine.

`yourteam/tally` is the program's **id**: `<owner>/<name>`, the name it runs under on every network, and `tally` is its crate's name. Put your own words in both places. The owner needs no claim: under an owner nobody holds, an id belongs to the first account that schedules it (§9). An id with no owner is refused.

What it wrote in `mine`, in reading order:

| | |
|---|---|
| `tally/contract/src/lib.rs` | `tally-contract`: all that whatever speaks to the program links. The id, `Op`, `Query`, `Reply` and `Contract`, which implements `program::Interface` with them |
| `tally/src/lib.rs` | the program: which tables it keeps, what it calls, what each op checks and writes, what each query answers |
| `tally/src/tests.rs` | its tests (§5) |
| `tally/README.md` | its guide, which its code carries: what `network_schema` with `guide` answers |
| `tally/program`, `tally/describe` | its two wasm crates, one line each: `program::export!(tally::Tally);`, the code a node runs, and `describe::export!(tally::Op);`, which turns an op's bytes into what a person reads |
| `tally/examples/interface.rs` | one line, `parts::interface!(tally::Tally);`, which writes every other part the code carries (§8) |
| `tally-view` | its view (§6) |

The workspace's own files are what make its bytes the SDK's bytes. If you bring your own workspace, copy them from a scaffolded one:

- `Cargo.toml` takes every SDK crate from `duck://duckpond-725bcad1/forge/programs` at one `rev`, the commit of the checkout the scaffold ran from. To build against an older SDK, check that commit out in `programs` first. Its `[profile.release]` is this repository's, since cargo reads it only from the workspace it builds, with a line that builds the view for speed: a view draws again at every event. Give each view you add such a line.
- `.cargo/config.toml` has cargo fetch `duck://` dependencies with the git command, which heeds the first line above. Cargo's own fetcher can't read a `duck://` address.
- `rust-toolchain.toml` pins the compiler, since the wasm differs between compilers.

What each part of the program is:

- **The interface.** `Op`, `Query` and `Reply` are borsh enums that derive `BorshSchema`. `#[derive(program::Ask)]` with `#[ask(Reply::Total(u64))]` on a query names its reply, which the SDK holds the program to (`const ANSWERS`), so a view asks `tally_contract::ask::Total` and gets a `u64`. A view lets the question stand and hears each answer that moved; the program declares nothing for it. ([the programs guide](../crates/system/programs/README.md) §2)
- **What it tells an agent.** `#[derive(program::Described)]`: `#[tool_about]` on each enum, and `#[tool_op]` or `#[tool_query]` on each variant, with whether its answer is its end (`ends = at_once`, or `later` where work goes on that its caller hears the end of), a description, a `returns` type and an example. `network_schema` reads these back. ([the programs guide](../crates/system/programs/README.md) §2)
- **State.** `Item` and `Map` from `store`, each one prefix in the program's own key space, and every one of them named in `TABLES` with its row type. That list is how an update that would misread old rows is caught before it lands, so a test fails on a key no table names, and a program that names none says `&[]`. ([the programs guide](../crates/system/programs/README.md) §3)
- **What it calls.** `program::calls!()` reads the crate's `Cargo.toml`: each `<name>-contract` crate it links is a program it speaks to, with the interface it was built against. A network that takes your update checks those against what it runs. To call another program, link its contract, and never its code. If your own contract crate links one, your program links it too, and the build tells you which.
- **What it cannot run without.** `Program::REQUIRES` names what yours needs on a network before its first block, a role where it reaches one (`roles`) and a program by id only where it calls that one (`programs`), and what its node code is granted there if it has any. Each grant but `submit` and `lane` is a power over the computers of whoever runs it, so ask those people for it by the program's name and the power's before your code states one. Such a program also says in `Program::ON_A_COMPUTER`, in one sentence, what that code does on a computer, which Nodes shows to the person whose computer it is. A founding, and Software when a person adds your program, read it from your code. tally needs nothing, so it says nothing. ([the programs guide](../crates/system/programs/README.md) §2)
- **Rules.** Check, then write. A refusal is an `Error` whose code tells the caller what to do (`invalid`, `not_found`, `unauthorized`, …). ([the programs guide](../crates/system/programs/README.md) §4)
- **Who.** `ctx.sender_account()` is the account the frame acts as, and refuses a key that holds none. Whoever reaches a node can sign a frame, so it stands on the first line, before any op is looked at; where an op needs no account to name, `ctx.signed_by_an_account()` there refuses the same key. ([the programs guide](../crates/system/programs/README.md) §5)
- **Others.** `ctx.query` reads another program, `ctx.emit` writes to one in the same frame, and an `Awaiting` program's `ctx.call(..).await` waits for an answer, across blocks if it must. ([the programs guide](../crates/system/programs/README.md) §6)
- **Describe.** `describe::export!(tally::Op)` shows an op by its own shape, which a new op needs nothing for. To word a title yourself, write a `describe(&Op) -> Description` and name it as the second argument. An op that can take something away also gets a sentence the app asks the person with before their key signs it, in a third wasm crate, `warning/`. ([the programs guide](../crates/system/programs/README.md) §7)

## 5. Test it natively

```sh run
cargo test --locked --workspace
```

From [`examples/tally/src/tests.rs`](../examples/tally/src/tests.rs):

```rust
fn chain() -> MockChain {
    let mut chain = MockChain::default();
    chain.seat::<Tally>(PROGRAM);
    chain.hold(key_of(ADA), ADA);
    chain.hold(key_of(BO), BO);
    chain
}

#[test]
fn an_add_that_would_overflow_is_refused_and_changes_nothing() {
    let chain = chain();
    add(&chain, ADA, u64::MAX).unwrap();
    let refused = add(&chain, BO, 1).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert_eq!(asked(&chain, Query::Total), Reply::Total(u64::MAX));
    assert_eq!(asked(&chain, Query::Added { account: BO }), Reply::Added(0));
}
```

The tests run the program's real `execute` and `query` over the same contexts the node gives it, natively and through bytes. `MockChain::submit` encodes the op, resolves the signer's account, runs the frame, runs everything it emitted depth first, and undoes it all on a refusal nobody absorbed, as the kernel does. `MockHost` is the program alone, and `host.refused(..)` asserts a refusal left nothing behind. A program that fills a role proves it with `conformance`. ([the programs guide](../crates/system/programs/README.md) §8)

Test what the contract says, not what the code happens to do. Also test the bytes a client sends that aren't an op (`submit_raw`): they are refused `invalid_input` before your code runs.

## 6. Your first view

The view crate, [`examples/tally-view/Cargo.toml`](../examples/tally-view/Cargo.toml):

```toml
[package]
name = "tally-view"
edition.workspace = true
version.workspace = true
publish = false

[package.metadata.ducktape]
ships = true
rides = "tally"

[lib]
crate-type = ["cdylib"]

[dependencies]
serde = { workspace = true }
tally-contract = { workspace = true }
view = { workspace = true }
```

and its test, from [`examples/tally-view/src/tests.rs`](../examples/tally-view/src/tests.rs):

```rust
#[test]
fn add_one_sends_add_and_the_total_that_moved_is_drawn() {
    let mut cx = seated(4);
    assert!(cx.has_text("Total: 4"), "{:?}", cx.texts());
    cx.host()
        .handle::<Submit<Tally>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.simulate_click("add");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Submit<Tally>>(), [Op::Add { by: 1 }]);
    cx.host()
        .handle::<Query<Tally>>(|_| Ok(tally_contract::Reply::Total(5)));
    cx.host().stand::<Tally>().moved();
    cx.run_until_parked();
    assert!(cx.has_text("Total: 5"), "{:?}", cx.texts());
}
```

A view is a wasm cdylib on `view`. It keeps serde state (the host saves it across a redeploy and hands it to the new build), builds a tree of elements in `render`, and talks to the world only through host methods its manifest declares (`CAPABILITIES`). `TestAppContext` opens it over a fake host that answers by request shape. An ask nothing answers fails the test, and every frame passes the accessibility audit, so a pressable element without a role fails it too.

What the example uses, and where each is explained in the [view README](../crates/sdk/view/README.md):

- `Reread<u64>` and `cx.reread(..)`: a read that keeps itself current. What it asks stands on the node while the view is open, and a block that moves the answer runs it again ("What changed").
- `cx.host().ask::<Submit<Tally>>(op)` and `cx.land(..)`: a write and its answer. `design::failure` words a refusal the way every screen does.
- `design::page`: the screen's title row over its body. A phone puts its own `←` and `···` in that row, so every screen that can fill a phone has one; a screen without it stands under a plain row of the phone's own ("A phone page").
- `design::button`, `design::refused`, `design::quiet`, `design::space`, `Theme`: the design kit. Use it and every screen reads the same on a desktop and under a finger.
- No timers and no polling. A state changes because an event arrived. What a view refuses is said with `design::goes_line`, which goes by itself once it was read.

[`crates/app/example-view/src/lib.rs`](../crates/app/example-view/src/lib.rs) is a larger one, using every core feature once. [sdk.md](sdk.md) lists what's already there (markdown, highlighting, tables, policies) before you draw one yourself.

A view reaches people two ways: packed into its program's code (it opens as that program's pane, §8), or listed on its own with `SetView` (§9).

## 7. Tools and widgets, with no code

A tool file gives every agent of the network, or one agent, a tool. It is a TOML file in files:

```toml
name = "tally_add"
description = "Add to tally as yourself and say the new total."

[input]
by = { type = "integer", description = "how much to add" }

[[step]]
op = "yourteam/tally"
body = { add = { by = "$by" } }
as = "total"

[returns]
text = "tally is at $total"
```

Put it at `/shared/tools/tally_add.toml` for every agent, or at `<home>/tools/tally_add.toml` for one, `<home>` being what files answers `Homes { accounts }` with. harness checks it against the live schemas when its folder, or the code of any program that runs, has changed, and offers it on the next model call. A file that doesn't fit is left out, and the system prompt says why. A tool sends only what its agent could send itself, as that agent, so it adds no power. Anything that needs logic belongs in a program. ([harness, Tool files](../crates/app/harness/README.md#tool-files))

A widget is the same idea for a room: a TOML file a channel's meta names, drawn by the chat view as a list, columns, a table, a stat or a checklist from one program's query. ([widgets.md](widgets.md))

## 8. Build and pack

```sh run
REPO=mine ../programs/tools/pack.sh --view tally-view tally ../tally-1.wasm
```

```
tally-view  <bytes>
source: mine <the checkout's HEAD>
code id: <64 hex digits> /…/tally-1.wasm
```

Run it from your program's own checkout, with the `programs` checkout at the commit your SDK pin names. `REPO` is what `Sources` will say the code was built from: the forge repository you push `mine` to, and leave it out while there is none. `tools/pack.sh` does the first three of these at once, then the rest in order:

1. builds the program's two wasm crates, `<name>-program` and `<name>-describe`, and `<name>-warning` where its folder holds a `warning/`, and checks the describe and warning modules' ABI;
2. runs the crate's `interface` example, which writes every other part its code carries: its interface with its tables, what it tells agents, what it calls and its README. A part the SDK gains later is written and packed the same way, with nothing to add here;
3. builds the view, with its notifier when the view crate exports one (`export_notifier!`), and puts it through the view gate (wasm-opt, then the ABI check);
4. packs them as a founding packs its own (`crates/sdk/pack`);
5. stamps the commit, when `REPO` is given and git sees no change in the checkout. A founding takes no program without that stamp;
6. prints the code id.

The code id is the sha256 of the blob as the network frames it: `program <length>`, a NUL, then the bytes. It is never the file's own sha256.

The bytes are the same from any checkout on one host triple, and Linux x86_64 is the reference. A build made elsewhere is a development build. Build on a machine of yours, or on a node that offers compute on your network.

### The next version

An update is where a program meets rows, clients and other programs that were there before it, so make one before you ship the first. This lets an account take back what it added: an op appended at the end of `Op`, its rule, its test, and the README that tells of it.

```diff run
--- a/tally/README.md
+++ b/tally/README.md
@@ -5,6 +5,8 @@

 - `Add { by }` adds to the count as the account that signs, and returns the new total. An add that
   would overflow is refused `invalid_input` and changes nothing.
+- `Take { by }` takes back what the signing account added, and returns the new total. More than it
+  added is refused `invalid_input` and changes nothing.
 - `Total` answers the count; `Added { account }` answers what one account has added.

-A query answers any reader. Nothing takes an add back.
+A query answers any reader.
--- a/tally/contract/src/examples.rs
+++ b/tally/contract/src/examples.rs
@@ -5,6 +5,10 @@
     Op::Add { by: 1 }
 }

+pub(crate) fn take() -> Op {
+    Op::Take { by: 1 }
+}
+
 pub(crate) fn total() -> Query {
     Query::Total
 }
--- a/tally/contract/src/lib.rs
+++ b/tally/contract/src/lib.rs
@@ -24,6 +24,13 @@
         example = examples::add
     )]
     Add { by: u64 },
+    #[tool_op(
+        ends = at_once,
+        description = "Take back what your own account added. Refused past what it added. Returns the new total.",
+        returns = u64,
+        example = examples::take
+    )]
+    Take { by: u64 },
 }

 #[derive(
--- a/tally/src/lib.rs
+++ b/tally/src/lib.rs
@@ -30,6 +30,7 @@
         let account = ctx.sender_account()?;
         match op {
             Op::Add { by } => add(ctx, account, by),
+            Op::Take { by } => take(ctx, account, by),
         }
     }

@@ -58,3 +59,15 @@
     ctx.set_return_data(program::abi::encode(&total));
     Ok(())
 }
+
+fn take(ctx: &ExecCtx, account: AccountNumber, by: u64) -> Result<(), Error> {
+    let added = ADDED.get(ctx, &account)?.unwrap_or(0);
+    let left = added
+        .checked_sub(by)
+        .ok_or_else(|| invalid(format!("your account added {added}, less than {by}")))?;
+    let total = TOTAL.get(ctx)?.unwrap_or(0) - by;
+    TOTAL.put(ctx, &total);
+    ADDED.put(ctx, &account, &left);
+    ctx.set_return_data(program::abi::encode(&total));
+    Ok(())
+}
--- a/tally/src/tests.rs
+++ b/tally/src/tests.rs
@@ -48,6 +48,18 @@
     assert_eq!(asked(&chain, Query::Added { account: BO }), Reply::Added(0));
 }

+#[test]
+fn an_account_takes_back_what_it_added_and_no_more() {
+    let chain = chain();
+    add(&chain, ADA, 5).unwrap();
+    add(&chain, BO, 3).unwrap();
+    let take = |by| chain.submit(Origin::Signed(key_of(BO)), PROGRAM, &Op::Take { by });
+    assert_eq!(take(4).unwrap_err().code, code::INVALID_INPUT);
+    assert_eq!(asked(&chain, Query::Total), Reply::Total(8));
+    assert_eq!(take(2).unwrap(), program::abi::encode(&6u64));
+    assert_eq!(asked(&chain, Query::Added { account: BO }), Reply::Added(1));
+}
+
 #[test]
 fn a_key_that_holds_no_account_adds_nothing() {
     let chain = chain();
@@ -68,5 +80,5 @@

 #[test]
 fn op_variants_only_append() {
-    assert_eq!(describe::variants::<Op>(), ["Add"]);
+    assert_eq!(describe::variants::<Op>(), ["Add", "Take"]);
 }
```

```sh run
cargo test --locked --workspace
git commit --quiet --all --message "tally: an account takes back what it added"
REPO=mine ../programs/tools/pack.sh --view tally-view tally ../tally-2.wasm
cargo run --locked --quiet --manifest-path ../programs/Cargo.toml --package pack --bin schema-diff -- ../tally-1.wasm ../tally-2.wasm
```

`schema-diff` prints each difference between two programs' code: `+` for one that old bytes read the same, and `!` for one that breaks what clients, stored rows and stored ops already hold, or for an op or a query that is gone, and then it fails. Here it prints only `+`. Networks that follow yours compare an update the same way before they set it by themselves (§10), which this page's own test holds these two builds to. They hold back only one that reads old bytes otherwise. One that drops a name goes in there, and whoever used the name is refused, so stop at that `!` yourself.

## 9. Ship it on your network

With no network of your own yet, found one on this computer first: core's `docs/start-a-network.md` takes a few commands, and it is where to try a program before anyone else meets it.

The whole path, as JSON calls (harness's `network_call` and `network_query`, or `ducktape op` and `ducktape query` with the same JSON):

```sh
ducktape blob put tally-1.wasm --kind program --wait
```

```json
network_query {"program": "programs", "query": {"program": "yourteam/tally"}}
network_call  {"program": "programs", "op": {"schedule_over_in": {"expected": null, "blocks": 60, "change": {"set": {"program": "yourteam/tally", "code": {"sha256": "<code id>"}, "params": ""}}}}}
network_query {"program": "programs", "query": {"program": "yourteam/tally"}}
network_query {"program": "programs", "query": {"sources": null}}
```

`expected` is the code under the id now: `null` for the first version, and `{"sha256": "<the code Program named>"}` for every one after it.

1. **Put the code.** `ducktape blob put --kind program --wait` uploads it, and returns once two thirds of the validators hold it. The programs role schedules only code the blobs role holds, of kind `program` ([roles.md](roles.md), "Updating a program"). An agent on harness puts the file with `blob_put` (kind `program`), which answers `entry`: the blob as a blobs Put names it, `{"id": {"sha256": "<code id>"}, "kind": "program", "len": <framed length>}`. It sends blobs `{"put": {"blobs": [<entry>]}}` with that entry as it is, and waits until blobs `{"held": {"blob": ..}}` answers. `len` is the framed length, the code's size plus `program <size>` and its NUL, never the file's size: a bundle whose `len` is wrong is accepted and never held. For a 953,758-byte code, `len` is 953,773.
2. **Read what runs.** `Program` names the code under the id now, or none. Keep it: it is your way back.
3. **Compare the interfaces.** §8's `schema-diff`, with the running code (§10 fetches it) first and yours second. Stop at any `!`.
4. **Schedule over what runs.** `ScheduleOverIn { expected, blocks, change }` takes the change only while `expected` names what is under the id, both just before its height and once every change already waiting for that id has landed. So two agents shipping one program from the same base can't both land: the second is refused `wrong_state`, naming what is really there or waiting. Stop and read when that happens, and never retry blindly. The change also lands only over that code: made over one still waiting that then does not land, it ends in `Unlanded` too, and you schedule it again over what runs. `blocks` is counted from the block that carries the op, and is at least `programs_contract::NOTICE` (60). Under an id that already runs, the code is swapped and the state, the account and the id stay. Under a new id, the program is admitted, its `init` gets `params`, and identity registers its account.
5. **Check it landed.** Past the height, `Program` names your code id, `Sources` names your commit, and `Landed` lists the change. If `Program` still names the old code, `Unlanded` lists the change with why: the kernel refused it (the code does not load, or the program does not answer), someone cancelled it, or the vote overruled it. While it is in `Scheduled`, it still waits, even past its height: a network that prepares new code first takes it in once enough validators have prepared it, `Preparations` names the ones that have, and `Cancel` takes the change back.
6. **Roll back** the same way: a `Set` of the code id you kept in step 2, with `expected` your own code id. A new program goes with `{"remove": "yourteam/tally"}`, expected your code id too. A removal drops the program's state and keeps its holder: a later `Set` of the same id admits it fresh, `init` and all, with nothing it kept before.

Who may change an id: its holder (`{"owner": "yourteam/tally"}`). A free id belongs to the first account that schedules it, unless its owner's name is held (`{"namespace": "yourteam"}`): then only that holder makes new ids under it. `Own` hands an id on. A program that fills a role has its code `Set` by its holder like any other, and only the validators' vote removes, renames or publishes it with its roles, and changes every part of one that fills `crosspond` ([roles.md](roles.md), "Updating a program"). A view alone is listed with `{"set_view": {"name": "yourteam/tally-view", "view": {"sha256": "<id>"}}}` and checked with `{"views_at": {"at_height": <height>}}`.

## 10. Take another network's release, and let others take yours

Another network may already run the fix you want. Its code is a blob anyone can read, and its id is its proof:

```sh
ducktape --node <their node> query programs '{"program": "forge"}'
ducktape --node <their node> blob get <their code id> > forge.framed
sha256sum forge.framed
python3 -c 'import sys; b = sys.stdin.buffer.read(); sys.stdout.buffer.write(b[b.index(0) + 1:])' < forge.framed > forge.wasm
ducktape --node <your node> blob put forge.wasm --kind program --wait
```

1. Ask their programs role which code runs (`Program`) and which commit it came from (`Sources`). A query is signed, so it needs a wallet key, and an account on their network only where that network answers its own alone (core's `docs/found-a-network.md`, "Read a network from outside").
2. `blob get` writes the blob as framed. The framed bytes' sha256 is the code id: if it differs, the bytes are not what they say they are, and you stop there. That check is the only trust you need, in them or in the path between you.
3. Drop the frame header (everything up to and including the first NUL). What's left is the code.
4. Put it on your own network. The id `blob put` prints must be the same id.
5. Then §9 from step 2: read what runs here, `schema-diff` against it, schedule, check, keep the way back.

Whether your nodes can run it is not yours to work out. Code says which protocol version its host calls and its upgrade need (its `ducktape.since` section, which packing writes from the code itself), and the programs role refuses to schedule it on a network that runs an older one, naming both. Vote that version first, or build the program from its source commit on an SDK your network runs (§8).

**A linked network takes yours by itself.** Where two networks are linked, `ducktape-industries/release` carries the releases: yours publishes a version in a channel, theirs follows the channel, and what comes together is asked for there in one vote, which each validator's person answers in Approvals, or, with Automatic turned on for your network, is set with nobody asked ([its README](../crates/app/release/README.md), "Following"). By itself it sets one only when all of these hold, and otherwise asks a person there:

- the program already runs there under the same id. release never installs a new one;
- the network's vote turned Automatic on for your network and let release put new code under what runs (or the id's holder there lists release's account), and your program does not send as other accounts;
- the release changes no params;
- your new code reads everything the old code wrote, and each program it calls answers there as your code was built to expect. That is what `schema-diff` tells you in §8, and what `TABLES` and `calls!()` put in your code.

## 11. The model in twelve lines

1. A network is a set of programs that every node runs on the same blocks. A block carries frames, and a frame is one signed op and everything it causes.
2. A program is wasm under an id. It has `execute` for an op, `query` for a read, and its own key space of state.
3. The kernel calls a few programs by role (`programs`, `identity`, `blobs`, `access`, `ownership`, `egress`, `scheduler`, …). Any program that speaks a role's interface may fill it.
4. `ctx.sender()` is the account a frame acts as, which the identity role resolves from the key that signed it.
5. After an op runs, the ownership role checks the owned keys it wrote; the program does not decide that itself. On a network that fills the access role, which a founding does not, that role also checks what the op needs before it runs.
6. A refusal undoes the frame. Messages a program emits run in the same frame, depth first, and a call that has to wait parks the frame across blocks.
7. Code, files' bytes and git objects are blobs. A blob's id is the sha256 of its framed bytes, and code runs only once the blobs role holds it.
8. The programs role holds the schedule: `Set`, `SetView`, `Remove` and `Publish` land at a height, each scheduled over the code it expects to replace (`ScheduleOver`). An id has one holder, and a role program changes only by the validators' vote.
9. A program's code carries its schema, its tools, its describe module, its warning module where it ships one, its view and its source commit as sections. Agents and clients read them from the code that runs.
10. A view is wasm on a device. It reads through queries and writes through ops the reader signs, and hears changes as each block lands.
11. The egress role is the one way out: a program asks it, an elected node answers in a later block.
12. harness is the program that runs agents: a model call per turn through egress, and each tool call as a frame as the agent.

## 12. Exact signatures

Copy these; do not infer them.

```rust
impl Program for P {
    const NAME: &'static str;
    type Op;
    type Query;
    type Reply;
    const TABLES: &'static [Table] = &[TOTAL.table(), ADDED.table()]; // every table it keeps, or &[]
    const ANSWERS: Option<Answers<Query, Reply>> = Some(Query::ANSWERS); // what `#[ask]` says answers each query
    fn calls() -> Option<Calls> { program::calls!() }                 // the contracts its Cargo.toml links
    fn tools() -> Tools { Tools::of::<Op, Query>() }
    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error>;
    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error>;
}
impl Interface for Contract { const NAME; type Op; type Query; type Reply; const RETURNS: &'static [Return] = <Op as Described>::RETURNS; }
program::export!(p::P);         // the whole of its program/ crate
describe::export!(p::Op);       // the whole of its describe/ crate
parts::interface!(p::P);   // the whole of its examples/interface.rs

ctx.sender() -> Result<Principal, Error>
ctx.sender_account() -> Result<AccountNumber, Error>
ctx.env().height, ctx.env().time
ctx.set_return_data(bytes)
ctx.query::<Q, R>(program, &q) -> Result<R, Error>
ctx.emit(target, &op, reply) -> MessageId

Item::<T>::new(key)              .get(ctx) -> Result<Option<T>, Error>   .put(ctx, &v)   .update(ctx, |v| ..)
Map::<K, V>::new(prefix)         .get(ctx, &k)   .put(ctx, &k, &v)   .remove(ctx, &k)   .range(ctx, &page)

MockChain::default()   .seat::<P>(id)   .hold(key, account)   .submit(Origin::Signed(key), id, &op)
                       .submit_raw(origin, id, bytes)   .query::<Q, R>(id, &q)   .at(height, time)
MockHost::default()    .exec(env)   .query(env)   .refused(|| ..)

impl View for V { const NAME; const DESCRIPTION; const CAPABILITIES; fn attach(&mut self, &mut Window, &mut Context<Self>); }
export_view!(V);
cx.reread(self, |view| &mut view.slot, |view, reading| reading.host().query(p::ask::Variant { .. }), Self::read)
cx.host().query(p::ask::Variant { .. }).await -> Result<Reply, Error>
cx.host().ask::<Submit<P>>(op)   cx.land(work, |view, answer, cx| ..)
```

## 13. Commands

```sh
programs/tools/scaffold.py workspace <owner>/<name> FOLDER       # a new repository, on the checkout's commit
cargo test --locked --workspace                                  # the program and the view, natively
cargo clippy --locked --workspace --all-targets -- -D warnings
REPO=<repo> programs/tools/pack.sh --view <view crate> <program crate> OUT.wasm   # build, pack, code id
REPO=<repo> programs/tools/pack.sh --alone <view crate> OUT.wasm # the same for a view with no program behind it
cargo run --locked --manifest-path programs/Cargo.toml -p pack --bin schema-diff -- OLD NEW   # + appends, ! breaks or drops a name
ducktape blob put OUT.wasm --kind program --wait                 # put, held
ducktape blob get <id>                                           # framed bytes, from any node
ducktape query programs '{"program": "<id>"}'                    # what runs
ducktape op programs '{"schedule_over_in": {"expected": .., "blocks": 60, "change": {..}}}' --land   # swap, over what runs
```

## 14. Traps

- The code id is the sha256 of the framed blob, not of the file. `pack.sh` prints the right one.
- A change sooner than `programs_contract::NOTICE` blocks after its own block is refused. The refusal names the first block it would take.
- A change refused `wrong_state` means someone else's deploy got there first or is waiting. Read what's there before anything else.
- A blob you put isn't code the network may run until the blobs role holds it.
- A new id with no `<owner>/` is refused.
- An `Op` whose work goes on after its answer says `ends = later` and ends that work once, on every way it can stop. ([awaits](../crates/system/awaits/README.md))
- An `Op` appended by an update needs its entry in `RETURNS` too, when it returns something: the contract takes it from `#[tool_op(returns = ..)]`, and a contract that says otherwise than its program fails the pack.
- A view whose SDK pin is older than a reply it reads can't decode it.
- A field added to an existing variant changes its bytes. That's a new variant.
- A table whose stored type changes is a new table. Rows already written keep the old shape.
- An owned row deleted and written again belongs to its new writer.
- A branch goes with forge `DeleteBranch {repo, branch, expected}`: the full ref name and its full oid. A git push deletes a branch only where the repository's settings allow deletes (`Configure`), while `DeleteBranch` doesn't read that setting.
- Code `tools/pack.sh` packs from a checkout with changes git sees carries no source stamp, and `Sources` says so.
- A build without `--locked` can move the lock and the bytes. pack.sh builds with it.
- A test that presses keys focuses the node first, and every frame a view test reaches passes the accessibility audit.
