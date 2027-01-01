# describe

What an op means to a person, as the program that runs it says.

A program ships a standalone wasm module in the custom section
`ducktape.describe` (`SECTION`) of its code blob, beside `ducktape.view`;
the kernel ignores both. The module has no imports and exports one pure
function:

```text
export memory
export alloc(len: u32) -> u32
export tell(ptr: u32, len: u32) -> u64       (ptr << 32) | len
export describe(ptr: u32, len: u32) -> u64   (ptr << 32) | len
```

`tell` reads the borsh op bytes the host wrote into an `alloc`ed buffer
and answers the op's `Description`; `0` (an empty answer) when the bytes are
no op of its. `describe` answers the same in the form hosts read before
`tell`; a host asks the first of `ANSWERS` the module exports. A program's
`describe/` crate is the module, one line: `describe::export!(poll::Op)` shows
an op by its own shape, its variant's name as the title and its fields as they
are named (`describe::of`), and `describe::export!(poll::Op, poll::describe)`
by the program's own `describe(&Op) -> Description`, for an op a person should
read in better words (`make wasm-programs`). An op a view sends by a trait
(docs/roles.md, "Traits") is none of the program's `Op`, so a program people send
such ops names a third function, which reads those bytes and says them in the words of
its own op that does the same: `describe::export!(chat::Op, chat::describe, chat::describe_by_trait)`.

`Value` is a small vocabulary, so a reader can show an account
as a name, a program as a link, a hash short. It may gain kinds at its end, and
whoever adds one says how the first kinds put it (`Value::in_first_kinds`, which
the compiler makes them answer): an op inside an op (`Value::Op`, below) as its
bytes, and something a program keeps (`Value::Item`, below) as the words the op has
for it. `tell` writes each value in the first kinds, which every reader
knows, and beside it as it is, in an `abi::open::Open`, where it holds a later
one; the wire a view reads it over does the same. So a reader built before a
kind shows that part as the first kinds put it and the rest as ever: a person
asked to approve an op never loses the whole of it over one value. `describe`
answers in the first kinds alone, for its readers refuse any other.

An op that carries one another program runs (a vote on a role's op) gives it as
`Value::Op`: the bytes and whom they go to. No program words another's op, since
the program behind a name or a role is replaced while this code stays. Whoever
runs the modules and answers for them (the app's host, for `program.describe` and
for the card a person signs on) asks the program that runs the carried op now
(`Description::carried`) and puts its words in (`Description::unfolded`): its title
follows this one, its fields take the field's place, one level deep, and an op
nobody can say stays its bytes. A description is anyone's bytes, so it has one
carried op asked, its first: any other is shown as its bytes. So no view and no
card meets a `Value::Op`.

An op that names something a program keeps, such as a room by its id, gives it as
`Value::Item`: the program, the path of its links and the op's own words for it.
The module reads nothing but the op, so it knows no name: a view asks the program
for it now (`view::labels::of_paths`), and shows the op's words where there is none.
What does not exist until the op has run is no item yet.

## What an op takes away, or opens, and whether it counts

A program whose ops can take something away from a person (a key, an agent, a
document), or let a program or an agent do something on a computer of theirs, says
so itself, in a second module of the same shape: `warning(&Op) -> Description` in
its `warning/` crate (`<name>-warning`), beside the one `export!` line, packed as
the custom section `ducktape.warning` (`WARNING_SECTION`). An op that does neither
answers the empty
description; one that does answers `Description::warning`: for each language, by
its tag and with `en` among them, a first line that says what happens and lines
that say what follows from it. An account, a key or a program in a line is a
part of its own (`say!`), and the app shows it by the name it knows it by. An
app shows at least `SHOWN` characters of a part, so `Description::warning` cuts a
longer sentence into several, and it is read to its end. The
lines of a program of ours stand in that crate's `pack/`, so a language is added
by its file (`crates/system/identity/warning`).

The same module says whether an op counts: whether it says a person's yes, casts their vote,
changes who acts as them or gives away what is hard to get back, so that an account with a guard (identity's `AddGuard`, a key that signs only
after a face, a fingerprint, a device's passcode, a passkey or words on paper) does it only signed by one. The program
keeps that once, as `counts(&Op) -> bool` in its contract crate, a match with no `_` arm, and gives it
to both who need it: its entry point refuses by it (`identity_role::by_guard(ctx)?` before an op
that counts), and its warning crate's line names it, `describe::export!(Op, warning, counts =
poll_contract::counts)`, which `tell` answers after the words (`Said::counts`). So the app knows before
it signs which key to sign with, and keeps no list of any program's ops. The answer comes from the op's
bytes alone. A module that names no such function, and one built before this, says that none counts.

The app shows the lines as a key signs, so nobody reads them where a person let
somebody else send the op as them (identity's `ActAs`). An op that opens a person's
computer counts on their having read what it opens: the program refuses it then, with
`identity_role::in_person_or_agreed` (`crates/system/halo`, `crates/halo-extension-workspace`).
It lets one through for somebody who agreed ahead to whatever that asker asks (`AgreeAhead`), whose own
warning says that it is anything they can do themselves.

```rust
Description::warning([
    ("en", vec![
        say![Value::Account(12), " stops for good"],
        say!["Every key is dropped, and nothing brings it back."],
    ]),
    ("ko", vec![
        say![Value::Account(12), " 계정이 영구히 멈춥니다"],
        say!["키가 모두 지워지고, 되돌릴 수 없습니다."],
    ]),
])
```

A line out of a pack says its account, key or program as `DRAWN`, and `around`
puts the value where the sentence has it, wherever its language puts it.

An app reads it before its key signs an op a view asked for. Warned, the person
sees those lines first on the app's own card, in the language the app is in,
with whose words they are beneath, and nothing is signed until they approve. A
section that is there but cannot be read, or a module that fails on the op, asks
as well: the app cannot tell what the op takes away. A program with no such
section marks nothing, save the one that fills the identity role: accounts and
keys are lost there, so the app asks before each of its ops until it ships one.
So a warning holds an op back; it never lets one through, and the app keeps no
list of which ops are dangerous.

Match the ops exhaustively, with no `_` arm, so whoever adds an op decides.

### Short and calm

A person meets these lines while they are in the middle of something else, and has to understand them at once. The
first asks for what a yes does, and one to three short sentences say how far it goes and how it ends:
`Always approve grok?` / `It can do anything you can here, without asking.` / `Your keys stay yours.` /
`Turn it off any time in Settings.` Say what it means and stop there. A list of all that could go wrong frightens
people and isn't read, and the more dangerous the op, the longer that list gets. One sentence that is true of all of it
tells them more. What they may want to look up stands in the program's guide.

## What the card says first

The module reads nothing but the op, so it can name a room by its number and no more. Whoever says yes to many
ops a day needs what changes, against what stands now, to catch the wrong one among them: which app, from which
version to which, who has to approve it, by when. Only the program knows that, so it says it itself, as it runs, by the
trait `confirming` (`crates/traits/confirming`): given the op, it answers in each language it brings a title that says
what changes, a sentence for each thing that follows, and the facts that tell a right request from a wrong one, each
under its label. The app shows those first and folds the description's fields under them, whole, so nothing the op holds
goes unshown. A program without the trait, or without words for this op, leaves the card with the description.
The panel under a button of a `json-render` block, which asks before the op goes to the app, says the same.

- **Say what the person gets or loses, in their words.** `Pages goes back to an earlier version`, never the op's name, a
  height or a count of blocks: `in_blocks`, `takes_effect` and `utc_day` turn those into a length of time and a day.
- **A name alone tells no two things apart.** Whoever made a thing chose what it is called, so what nobody else can have
  stands beside it: an app's whole id, the program an item is kept in, an account's number where another goes by the same
  name (`called_apart`).
- **What nothing says is told to be missing.** Where the op holds something that none of the words say, answer `in_part`,
  and the fields stand open on the card.
- **An op that carries another program's op** (a vote, a request) asks that program for the words (`words_of`) and adds
  what it alone knows, as valset adds whose approval the change waits for. It never words another's op itself. A program
  that is answering can't be asked back, so what the other needs of it goes with the question (`Sending::block_time`).
- **An op may name what an earlier step of the same press is about to make.** Its number is nobody's yet, so say it as
  the new one (`the new account`): the app asks with two numbers in its place and shows only words that are the same for both.
- The words stand in the crate's `pack/` under `no_network_may_word`, since a person agrees to what they say.

What takes something away or opens a computer still says so in the `warning` module, which holds the op back.

## Versions

A host describes with the program's current code, whatever height the op
landed at. So old op bytes read the same under new code: an `Op` enum only
grows at its end, a published op stays, and one that goes before it was published
leaves its tag taken (`crates/system/programs/README.md`, "A published op or query stays"). Each program's
test holds it over `variants`: the variant names in tag order, read from the
enum's borsh schema (the tags and names schema-diff reads), a tag no variant
holds written `-`, up to the last tag. An op the module cannot read, one of a
tag no variant holds among them, is `None`, and the reader falls back to its bytes.

## Repository overview

what an op means to a person: the pure wasm module a program ships in its
`ducktape.describe` section, the one that says what an op takes away
(`ducktape.warning`), and the sandbox that runs them
