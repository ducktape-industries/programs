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
- [The agents a founding starts with](crates/sdk/founding/agents/README.md)
- [Writing a program](crates/system/programs/README.md)
- [Roles and accounts](docs/roles.md)
- [SDK](docs/sdk.md)
- [Building an app of your own](crates/system/programs/README.md#build-an-app-of-your-own)
- [Tool files](crates/app/harness/README.md#tool-files)
- [Widgets](docs/widgets.md)

## Crates

- `crates/sdk`: what a program or a view is written with, and what founds a network
- `crates/system`: the system programs
- `crates/app`: the applications and the views
- `crates/halo-extension-<name>`: the work a program does on nodes, in `halo`; where neither folder
  above holds the program itself, its chain side in `chain` and its shapes in `contract`
- `crates/roles`: what whoever fills a role is asked, each role a crate
- `crates/traits`: what programs ask each other for, by whichever program does it
- `crates/protocols`: what two linked networks say to each other
- `crates/lib`: what several programs share
- `crates/vendor`: others' crates kept here with changes, each `README.ducktape.md` saying which

A crate's contract is the `README.md` beside its `Cargo.toml`; a crate without one says what it is in
the header of its `src/lib.rs`. A program's README is also its guide: its code carries it, and
`network_schema` with `guide` answers it. `abi`, `borsh-json`, `ducklink` and `gitcore` are core's, each
at the commit `Cargo.toml` pins.

## License

[Apache-2.0](LICENSE). What others made keeps its own license, beside it: each crate under `crates/vendor`,
the typefaces in `crates/sdk/design/assets/fonts`, and
Unicode's emoji list in `crates/app/conversations/src/emoji.rs`.
