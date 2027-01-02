# programs

The tools of a [Ducktape](https://github.com/ducktape-industries/ducktape) network and the SDK they are written with.
Chat, pages, tasks, files and Git are each a WebAssembly program in this repository, beside the screen that the app
draws for it, and so are the programs that keep a network's accounts and votes and run its agents.

We include a program here only if we would fix it for a network we have never met. People can build a
network from this repository, so including a program is a promise to maintain it. Experiments start in
`programs-lab`, which has no GitHub mirror. Bringing one here takes a decision by one of Ducktape's owners.

To write one yourself, start with
[Build an app of your own](crates/system/programs/README.md#build-an-app-of-your-own). It takes you from a small working
program to one of your own, tested on your computer, and needs a network only once you want to share it.

Changes are made on Ducktape's own forge. The copy on GitHub follows its `main` and takes no pull requests or issues.

The host and kernel ABI come from the revision pinned in `Cargo.toml`. Native consumers
that link core alongside the SDK use that same revision so their ABI types agree.

## Guides

- [Development and builds](docs/development.md)
- [The agents a founding starts with](crates/founding/agents/README.md)
- [Writing a program](crates/system/programs/README.md)
- [Roles and accounts](docs/roles.md)
- [SDK](docs/sdk.md)
- [Building an app of your own](crates/system/programs/README.md#build-an-app-of-your-own)
- [Tool files](crates/app/harness/README.md#tool-files)
- [Widgets](docs/widgets.md)

## Crates

Where a crate stands says what it is. `tools/check-layout.py` reads this list and refuses one that stands in no place of it.

- `crates/app/<app>`: an application, whole. Beside its rules stand `contract` (the shapes that whoever speaks to it links),
  `program`, `describe` and `warning` (the code that ships), `halo` (its work on a computer), `view` (its screen),
  `sealed` or `client` (what a person's device does with it, which other apps' screens link too), and each library that
  only it is built from
- `crates/system/<program>`: the same for each system program
- `crates/sdk/<crate>`: what every program and view is written, described and packed with
- `crates/lib/<subject>/<crate>`: what several of them are built from besides ([docs/sdk.md](docs/sdk.md))
- `crates/roles/<role>`: what whoever fills a role is asked
- `crates/traits/<trait>`: what programs ask each other for, by whichever program does it
- `crates/protocols/<protocol>`: what two linked networks say to each other
- `crates/founding`, `crates/founding/<crate>`: what founds a network from all the programs here
- `crates/testing/<crate>`, `crates/testing/other/<role>`: what tests are written with, and for each role a second program
  that fills it
- `crates/vendor`: others' crates kept here with changes, each `README.ducktape.md` saying which

A view stands with the program whose code carries it, the one its `Cargo.toml` says it `rides`. A crate is called after its
folder: `crates/app/chat/view` is `chat-view`. One whose own name says it all keeps that alone, as `software-view` in
`crates/app/updates` does.

A crate's contract is the `README.md` beside its `Cargo.toml`; a crate without one says what it is in
the header of its `src/lib.rs`. A program's README is also its guide: its code carries it, and
`network_schema` with `guide` answers it. `abi`, `borsh-json`, `ducklink` and `gitcore` are core's, each
at the commit `Cargo.toml` pins.

## License

[Apache-2.0](LICENSE). What others made keeps its own license, beside it: each crate under `crates/vendor`,
the typefaces in `crates/sdk/design/assets/fonts`, and
Unicode's emoji list in `crates/app/conversations/src/emoji.rs`.
