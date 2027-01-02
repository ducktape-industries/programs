# programs

Every app of a network is a program: code that all the network's computers run, under a name such as
`ducktape-industries/chat`, with rows only it writes. This program keeps the list of what runs and
changes it. A change is scheduled for a block to come, goes in there by itself, and leaves a record of
who made it. New code under a name that runs takes over the rows, the account and the links of the code
before it, for everyone at once, while people go on using the app.

Each name has a holder, who alone changes what runs under it. For what the network was founded with that is
the validators' vote. A name nobody holds belongs to the first account that puts something there, an agent's
included, so an app of your own needs nobody's leave.

## See what runs, and what changed

- **What runs here?** `programs` lists the names a page at a time, and `network_schema` with no program says what
  each is for. `sources` has the commit each was built from.
- **Who put this version on, and when?** `names` answers it for the names you give, as `brought`, beside who looks after
  each.
- **"Since yesterday this behaves differently."** `changes` of `landed` answers them, newest first: which name, who, when
  and the code before it. Where nothing landed then, no app changed. Look at the app's own settings and at what was
  written to it, and at `release`, which also brings new versions of the app on people's own devices.
- **Is something under way?** `changes` of `waiting` has what is still to land, `preparations` what the validators' computers have
  yet to prepare, and `changes` of `unlanded` what never came, with why.

## Build an app of your own

Much of what people ask an app for needs none, and the rest of this table works today with nobody to look after it later:

| what they want | what does it |
|---|---|
| something an app here does, or one this network can add | that app (`network_schema` with no program), or Software, which updates' guide has under `## Add an app` |
| you, or every agent, to do several steps in one call | a tool file: harness's guide, `## Tool files` |
| a list, a count or a chart where people talk or read | a drawn block in a post or a page, which can ask any program for its values |
| other words in a screen | profile's `say` |
| one thing kept in common that nobody may write past a rule: who may do what, what counts, what comes next | a program |
| that thing seen and pressed by people | its view, which the same code carries |
| an agent that answers in it, or sees to something of it by itself | `## Put an agent in an app`: often nothing at all |

A program has no clock but the block's, no randomness and no way to the internet (egress goes there and answers in a
later block), and everyone on the network can read what it keeps.

**Building takes a computer** that reaches the internet and runs commands for you. The workspace program gives an agent one once
a person lends it, and its guide says how. On it stand `git`, `python3` 3.11 or newer and [rustup](https://rustup.rs), and to
pack what ships, Binaryen's `wasm-opt` 132 and `wasm-tools`; all of them install into your own folder. A computer that only takes
compute's runs does too, where it offers those tools and the ports 443 and 53: each block of commands below is then a run, and what
it leaves in `$OUT` you commit to forge yourself. Look for the computer before you promise the app: without one there is no way to
build it, and the person has to hear that first, with the one thing to do about it.

### Choose its name

An app runs under an id, `<publisher>/<name>`. The publisher is one word for everything your team puts up; a name with none
belongs to the programs that make up the network itself. Choose before it first goes live: a rename keeps the app's data, its
account and its old links, but the old name is never free again, and each network that runs the app has a rename of its own to
do.

- **Name what it does,** never the person, computer or network it was first made for, and not the product either, since the
  next one makes that name untrue. `storage-folder` holds for a laptop's disk and for a shared drive. An adapter is the
  exception: it exists for one product, so it is named after it, its family first, as in `model-adapter-anthropic`.
- **One word where one says it,** as `compute` and `egress` do. Where several apps belong together, the family comes first and
  then what sets each apart, so that they stand together in every list: `storage-folder` and `storage-bucket`, `forge-ci` and
  `forge-sync`.
- **What it owns carries its id.** Its lanes on halo begin with `<publisher>/<name>/`, and its crates have its name. A
  permission that a computer gives carries none, since it belongs to halo.

### Get the source, and a repository of your own

The source of the SDK and of every app a network can be founded with is public. Any git reads it, with no key and no
account:

```sh run
git config --global url."https://dl.ducktape.industries/source/".insteadOf duck://duckpond-725bcad1/forge/
git clone duck://duckpond-725bcad1/forge/programs
programs/tools/scaffold.py workspace yourteam/tally mine
cd mine
git init --quiet
git add --all
git commit --quiet --message "tally and its view, as scaffolded"
```

The first line has git, and so cargo, read that address from its public copy; what you build names its SDK by the
address, so the line stays. A copy is made as a stable release goes out and ends at that release's commits. On the network the
address names, leave the first line out: its own forge answers there, with the source this guide was written beside. A git that
was never used on that computer wants a name before it commits (`git config --global user.name`, and `user.email`). The clone
takes all of its history, some 120 MB, since the copy serves no shallow one, and cargo's first build fetches it once more with
core's, some 160 MB.

`yourteam/tally` is the id it will run under and `tally` its crate. Put your own words in both places
here and below. `mine` then holds an app that keeps a list of things and counts them, whole and working, with every screen
such an app has: the list, a page for one thing, a form, and what stands there while it is read, where nothing is yet and where
something was refused, on a computer and on a phone:

| | |
|---|---|
| `mine/tally/contract/src/lib.rs` | what others may send and ask: `Op`, `Query`, `Reply`, each with the words and the example an agent reads |
| `mine/tally/src/lib.rs` | the rules: which rows it keeps, what each op checks and writes, what each query answers |
| `mine/tally/src/tests.rs` | its tests |
| `mine/tally/README.md` | its guide, which the code carries |
| `mine/tally/view/src/ui/` | what a person sees, a file for each screen: `list.rs`, `thing.rs`, `form.rs` |
| `mine/tally/view/src/lib.rs`, `mine/tally/view/src/act.rs` | what is read and which page is open; what a press sends |
| `mine/tally/view/pack/` | its words, `en.json` and a file for each other language |
| `mine/tally/view/src/tests/screens.rs` | every screen by name, to be drawn as pictures |
| `mine/tally/program`, `mine/tally/describe`, `mine/tally/examples` | what turns those into the code that ships, a line each |

### Write it

**For its screens, read `programs/crates/sdk/view/DESIGN.md` before you write a line.** It is two pages: what the person has to
meet first, which few parts an app is made of, what goes wrong, and how you look at your screens before anybody else does.
Whoever asked for the app won't mention how it should look, and will judge it by that.

Change the example into yours a step at a time, with the tests passing in between. How each part is written is in this
guide from `# Writing a program` on, a heading for each part, such as `## 2. Op, Query, Reply` and `## 5. Sender, origin,
identity`. Your copy has the same for the view, `programs/crates/sdk/view/README.md`, what a view need not draw itself,
`programs/docs/sdk.md`, and every app a network is founded with, to read as an example.

What people get wrong who know other systems:

- **Rows outlive code.** The next version finds the rows this one wrote and no step moves them, so a row's type is not changed
  later: a new field is a new table. The same holds for `Op`, `Query` and `Reply`, which others send and read by position: add at
  the end, take nothing out.
- **Everything kept is kept by every computer, for good.** Keep what a rule reads, not a record of what happened.
- **Nothing here is secret.** A password or a private note in a row can be read by whoever runs a node. The secrets program is for those.
- **A refusal undoes all of it.** Check first, then write, and end the refusal with what to do instead.
- **Say in the words what it does and what it can't.** The next agent here knows your app from its description, its examples and
  its guide alone. Write those as you write the op, and have the guide say what the app is for.

### Look at its screens

You can't tell from the code how a screen looks. This draws every one of them, on a computer and on a phone, light and dark, onto
a few sheets in a folder of the network's files:

```sh
../programs/tools/screens.py tally-view /shared/screens
```

Look at each with `image_view`, mend what you see by the design guide's questions, and draw them again. Then name the folder in
the change, so that whoever reviews it sees the same. The program that draws comes from the newest release of whoever your
network's people get their Ducktape from, for Linux and for a Mac with Apple silicon. In a compute run, which has no `ducktape`
to ask who that is, name their site in `PUBLISHER`, leave the folder out and copy the sheets it names to `$OUT`.

### Test and pack it

```sh run
cargo test --locked --workspace
REPO=mine ../programs/tools/pack.sh --view tally/view tally ../tally-1.wasm
```

The tests run the program's real code on your computer, as a node would, with accounts that send ops to it. Packing builds
the program and its view, puts its words, guide and interface into the one file, and ends with two lines to keep:

```
source: mine <the commit>
code id: <64 hex digits> /…/tally-1.wasm
```

The code id is what the network calls this code; it is not the file's own sha256. `REPO` is the name of its repository here, which
`sources` will answer with the commit. **Commit first, and keep the source on this network before you put the app up:** only code
packed from a committed checkout names its commit, an agent's change of a running app is refused without one, and whoever changes the
app after you starts from there. In a command that a computer runs for you, `ducktape` and git act as you, with no key:

```sh
ducktape call ducktape-industries/forge '{"create": {"repo": "mine", "hash": "sha1"}}'
git push duck://example-0a1b2c3d/@ducktape-industries/forge/mine HEAD:refs/heads/main
```

### Put it up

```sh
ducktape blob put program ../tally-1.wasm
```

It answers once the network holds the code. (`blob_put` with the kind `program`, then blobs `put` with the `entry` it
answered, does the same for a file in files.) Then read what stands under the name, and schedule over exactly that:

```json
network_query {"program": "programs", "query": {"program": "yourteam/tally"}}
network_call  {"program": "programs", "op": {"schedule": {"blocks": 60, "changes": [{"expected": null, "after": [],
  "change": {"set": {"program": "yourteam/tally", "code": {"sha256": "<the code id>"}, "params": ""}}}]}}}
```

The call ends by itself, a minute or so later, with what became of the change. Then look at it as its person will: send its op,
ask its query, and give the person its link, `duck://example-0a1b2c3d/@yourteam/tally`. Tell them who may use it, which is
everyone here unless your code says otherwise, and hand them a share in it (`## Share an app, or hand it on`).

### The next version

An update meets rows, screens and other programs that were there before it, so it is checked against the code that runs.
This one lets a miscount be taken back. It adds an op at the end of `Op`, its rule, its test and the words that tell of
it:

```diff run
--- a/tally/README.md
+++ b/tally/README.md
@@ -5,7 +5,8 @@ name, a note and a count, and stands in a list that everybody here reads and cha

 - `Add { name, note }` adds a thing, its count at 0, and returns its id. A name has at most 80
   characters and a note 500; an empty or a longer one is refused `invalid_input`.
-- `Count { id, by }` adds to its count and returns the new one. Nothing takes a count back.
+- `Count { id, by }` adds to its count and returns the new one. `Take { id, by }` takes back what was
+  counted by mistake; more than there is is refused `invalid_input` and changes nothing.
 - `Change { id, name, note }` changes what it is called and its note, and `Remove { id }` takes it away
   with its count, for good. Either is refused `not_found` for a thing that is not there.
 - `Things { page }` lists them, the first added first, and `Thing { id }` answers one.
--- a/tally/contract/src/examples.rs
+++ b/tally/contract/src/examples.rs
@@ -24,6 +24,10 @@ pub(crate) fn remove() -> Op {
     Op::Remove { id: 1 }
 }

+pub(crate) fn take() -> Op {
+    Op::Take { id: 1, by: 1 }
+}
+
 pub(crate) fn things() -> Query {
     Query::Things {
         page: PageRequest::first(20),
--- a/tally/contract/src/lib.rs
+++ b/tally/contract/src/lib.rs
@@ -57,6 +57,13 @@ pub enum Op {
         example = examples::remove
     )]
     Remove { id: u64 },
+    #[tool_op(
+        ends = at_once,
+        description = "Take back from the count of one thing what was counted by mistake. Refused past its count. Returns its new count.",
+        returns = u64,
+        example = examples::take
+    )]
+    Take { id: u64, by: u64 },
 }

 #[derive(
--- a/tally/src/lib.rs
+++ b/tally/src/lib.rs
@@ -39,6 +39,7 @@ impl Program for Tally {
             Op::Count { id, by } => count(ctx, id, by),
             Op::Change { id, name, note } => change(ctx, id, &name, &note),
             Op::Remove { id } => remove(ctx, id),
+            Op::Take { id, by } => take(ctx, id, by),
         }
     }

@@ -93,6 +94,16 @@ fn remove(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
     Ok(())
 }

+fn take(ctx: &ExecCtx, id: u64, by: u64) -> Result<(), Error> {
+    let mut thing = held(ctx, id)?;
+    let counted = thing.count;
+    let less = || invalid(format!("{counted} are counted, less than {by}"));
+    thing.count = counted.checked_sub(by).ok_or_else(less)?;
+    THINGS.put(ctx, &id, &thing);
+    ctx.set_return_data(program::abi::encode(&thing.count));
+    Ok(())
+}
+
 fn held(ctx: &QueryCtx, id: u64) -> Result<Thing, Error> {
     let gone = || {
         not_found(format!(
--- a/tally/src/tests.rs
+++ b/tally/src/tests.rs
@@ -97,6 +97,17 @@ fn what_cannot_be_kept_is_refused_and_changes_nothing() {
     assert_eq!(thing(&chain, 1).unwrap().count, u64::MAX);
 }

+#[test]
+fn a_miscount_is_taken_back_and_no_more_than_is_counted() {
+    let chain = chain();
+    add(&chain, ADA, "Coffee").unwrap();
+    count(&chain, ADA, 1, 5).unwrap();
+    let take = |by| submit(&chain, BO, Op::Take { id: 1, by });
+    assert_eq!(take(6).unwrap_err().code, code::INVALID_INPUT);
+    assert_eq!(take(2).unwrap(), program::abi::encode(&3u64));
+    assert_eq!(thing(&chain, 1).unwrap().count, 3);
+}
+
 #[test]
 fn a_key_that_holds_no_account_adds_nothing() {
     let chain = chain();
@@ -123,5 +134,5 @@ fn bytes_that_are_no_op_of_tally_are_refused() {
 #[test]
 fn op_variants_only_append() {
     let ops = describe::variants::<Op>();
-    assert_eq!(ops, ["Add", "Count", "Change", "Remove"]);
+    assert_eq!(ops, ["Add", "Count", "Change", "Remove", "Take"]);
 }
```

```sh run
cargo test --locked --workspace
git commit --quiet --all --message "tally: a miscount is taken back"
REPO=mine ../programs/tools/pack.sh --view tally/view tally ../tally-2.wasm
cargo run --locked --quiet --manifest-path ../programs/Cargo.toml --package pack --bin schema-diff -- ../tally-1.wasm ../tally-2.wasm
```

`schema-diff` compares the code that runs with the new one. `+` is an addition that everything there reads as before. `!` is
something that rows, screens or other programs already hold and the new code reads otherwise, or an op or a query that is
gone: stop there and add beside it instead. Then put it up as above, with `expected` the code `program` answers now.

- **One change at a time**, each seen working before the next, so that when something is wrong it is clear what did it.
- **Keep the code id that ran before.** `before` answers it too. It is the way back in one op.
- **`wrong_state` means somebody else is changing the app.** `changes` of `waiting` and of `landed` say who. Build yours on theirs; sending yours
  again as it is would take theirs back out.
- **Part of it becomes an app of its own?** Name that app where the new version does `impl Program for Tally`:
  `const SPLIT_OFF: &'static [&'static str] = &["mine/tally-prices"];`. Every network that takes the new version as an update then gets that
  app with it, by the same vote, held by whoever holds this one and with empty params. Unsaid, the new version goes in alone there and what
  moved is gone. Leave the name in the versions after it: only one the version before did not name yet brings anything.

### Have an act take the person's face

A person can have their account sign what matters only once they were checked, by a face, a fingerprint, a
device's passcode, a passkey or words on paper: a key that signs so is a guard (identity's guide, `## Let nobody approve or vote without my face`). What your app lets them
give away and never get back, money above all, belongs to that. Say which ops do, once, as `counts`, and hand it to both who go by
it. Your program refuses such an op where an account that has a guard signed it with another key. The app reads the answer out of
your code before it signs, says on a card of its own what is signed, and asks for the face. It takes both: without the refusal
somebody with a copy of the everyday key sends the op past the app, and without the answer the app signs with that very key and
the person's press is refused.

Here a count of more than 100 at once takes it:

```diff run
--- a/Cargo.toml
+++ b/Cargo.toml
@@ -1,6 +1,6 @@
 [workspace]
 resolver = "2"
-members = ["tally", "tally/contract", "tally/program", "tally/describe", "tally/view"]
+members = ["tally", "tally/contract", "tally/program", "tally/describe", "tally/warning", "tally/view"]

 [workspace.package]
 edition = "2024"
--- a/tally/Cargo.toml
+++ b/tally/Cargo.toml
@@ -6,6 +6,7 @@ license.workspace = true
 publish = false

 [dependencies]
+identity-role = { workspace = true }
 program = { workspace = true }
 store = { workspace = true }
 tally-contract = { workspace = true }
--- a/tally/README.md
+++ b/tally/README.md
@@ -6,7 +6,8 @@ name, a note and a count, and stands in a list that everybody here reads and cha
 - `Add { name, note }` adds a thing, its count at 0, and returns its id. A name has at most 80
   characters and a note 500; an empty or a longer one is refused `invalid_input`.
 - `Count { id, by }` adds to its count and returns the new one. `Take { id, by }` takes back what was
-  counted by mistake; more than there is is refused `invalid_input` and changes nothing.
+  counted by mistake; more than there is is refused `invalid_input` and changes nothing. A count of
+  more than 100 at once takes the person being checked, where their account asks for it.
 - `Change { id, name, note }` changes what it is called and its note, and `Remove { id }` takes it away
   with its count, for good. Either is refused `not_found` for a thing that is not there.
 - `Things { page }` lists them, the first added first, and `Thing { id }` answers one.
--- a/tally/contract/src/lib.rs
+++ b/tally/contract/src/lib.rs
@@ -66,6 +66,11 @@ pub enum Op {
     Take { id: u64, by: u64 },
 }

+/// Which ops an account that has a guard does only signed by it.
+pub fn counts(op: &Op) -> bool {
+    matches!(op, Op::Count { by, .. } if *by > 100)
+}
+
 #[derive(
     Clone,
     Debug,
--- a/tally/src/lib.rs
+++ b/tally/src/lib.rs
@@ -34,6 +34,9 @@ impl Program for Tally {

     fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
         let account = ctx.sender_account()?;
+        if tally_contract::counts(&op) {
+            identity_role::by_guard(ctx)?;
+        }
         match op {
             Op::Add { name, note } => add(ctx, account, &name, &note),
             Op::Count { id, by } => count(ctx, id, by),
--- a/tally/src/tests.rs
+++ b/tally/src/tests.rs
@@ -108,6 +108,24 @@ fn a_miscount_is_taken_back_and_no_more_than_is_counted() {
     assert_eq!(thing(&chain, 1).unwrap().count, 3);
 }

+#[test]
+fn more_than_a_hundred_takes_the_guard_of_an_account_that_has_one() {
+    let chain = chain();
+    add(&chain, ADA, "Coffee").unwrap();
+    count(&chain, ADA, 1, 101).unwrap();
+    let face = vec![70; 32];
+    chain.hold(face.clone(), ADA);
+    identity_role::mock::answer_identity(&chain);
+    identity_role::mock::guard(chain.identity_answers().unwrap(), ADA, &face);
+    let refused = count(&chain, ADA, 1, 101).unwrap_err();
+    assert_eq!(refused.code, code::UNAUTHORIZED);
+    count(&chain, ADA, 1, 100).unwrap();
+    let by_her_face = Origin::Signed(face);
+    chain
+        .submit(by_her_face, PROGRAM, &Op::Count { id: 1, by: 101 })
+        .unwrap();
+}
+
 #[test]
 fn a_key_that_holds_no_account_adds_nothing() {
     let chain = chain();
--- /dev/null
+++ b/tally/warning/Cargo.toml
@@ -0,0 +1,14 @@
+[package]
+name = "tally-warning"
+edition.workspace = true
+version.workspace = true
+license.workspace = true
+publish = false
+
+[lib]
+crate-type = ["cdylib"]
+test = false
+
+[dependencies]
+describe = { workspace = true }
+tally-contract = { workspace = true }
--- /dev/null
+++ b/tally/warning/src/lib.rs
@@ -0,0 +1,10 @@
+//! What the app reads out of tally's code before it signs an op: whether the op counts. None is held
+//! back by a warning; the view itself asks before it removes a thing.
+use describe::Description;
+use tally_contract::Op;
+
+describe::export!(Op, warning, counts = tally_contract::counts);
+
+pub fn warning(_: &Op) -> Description {
+    Description::default()
+}
```

```sh run
cargo test --workspace
git add --all
git commit --quiet --message "tally: more than 100 takes the person's face"
REPO=mine ../programs/tools/pack.sh --view tally/view tally ../tally-3.wasm
```

The first command writes the new crate into `Cargo.lock`, and packing finds `tally/warning` by itself. Put this up as the version
before.

- **It holds for whoever turned it on,** which each person does for themselves from `duck://example-0a1b2c3d/identity/approvals`.
  Everybody else counts as before, and no app can ask it of them.
- **An op takes it or doesn't.** There is one step, and `counts` sees the op alone, since the app asks it before anything is sent. A
  limit over what stands in your rows, such as so much a day, is a rule of your program beside it.
- **What takes something back never counts,** so that a person can stop a thing from whatever device is at hand.
- **What nobody signs at that moment passes:** what an agent does as itself, what somebody agreed to ahead, what your own program
  sends.

## Put an agent in an app

An agent is asked in a conversation, and its answer is a message there, whoever asks it and from whatever screen. So one
thing is to settle before you write anything: whose conversation that is. Take the first line that fits:

| what the person wants | where the agent is asked | what you write |
|---|---|---|
| to tell an agent "book me in on Friday" and have it use the app | where they talk with it already | nothing: an agent reads your ops with their examples and sends them |
| something seen to at a time, or once a figure crosses a limit: "every Monday, say what runs out" | in an event of calendar (`## Have an agent do something every week`), or by a trigger of triggers (`## Set one`) | nothing |
| to go on with others, or another day, about one thing the app keeps: "the customer wants this chair in oak now" | at that thing, where everybody finds the conversation again | the trait `resource` and a frame: `## An agent at a thing the app keeps` |
| what comes in looked at with nobody asking: "say so when an order can't be ready in time" | at that thing too, by the app itself | that, and a post in your op: `## An agent asked by the app itself` |
| to press once, read the answer on that screen and be done: "sum up this month" | in a conversation of the two, which quickchat keeps and your app knows nothing of | a question in the view: `## An agent asked by a press` |

Between a thing of the app's and a quickchat, ask whether anybody else reads the answer, or looks for it tomorrow. If so
it belongs at the thing. An app can well have both.

This holds for each of them:

- **What the app is to keep comes back by an op.** Where the agent finds a value, such as a price, a label or a flag, give
  the app an op for it and name that op in the question: "send `Flag` with the order's number". Never read a value out of
  its words, which it puts otherwise tomorrow.
- **The question says what it is about and what you want back.** The agent often knows nothing but that. Name the program
  and the thing, and it reads your queries itself. Rows pasted into the question, what they say of people above all, stay
  there once they are gone from the app. After a press it stands under the name of whoever pressed, so put it in words that
  they could have said.
- **No agent's number stands in your code,** since each network has its own agents. A view asks the trait `agents` who
  answers whoever looks at it (`Askable`). A program keeps the agent it asks in a row that an op sets.
- **Nothing waits for the answer.** It takes seconds or minutes, and does not come while the agent's plan is used up. Draw
  the conversation itself: it shows the agent at work, what stopped it, the answer, and a field to ask on. A view that
  reads the answer out of there to draw it itself has all of that to build.
- **An agent answers whom its manager lets it.** Your program asks as itself, so an agent that answers only some has to be
  let answer the program too (identity's guide, `## Choose whom an agent answers`).
- **A small job that is always the same** wants an agent of its own that starts light, which answers sooner and costs less
  (harness's guide, `## An agent that starts light`). Don't ask the program model yourself. It carries what whoever runs
  the agents asks, and behind its answer stands nobody who has your tools, a manager or a limit.

The three sections after this go on from the tally above. For the second alone, take from the first what draws a conversation:
`talks.rs` and its field `talks`, the seat `messaging_trait::NAME` it follows, the session it follows with `opened_by`, and
the crates `conversation` and `messaging-trait`. The third takes the conversation from the second.

## An agent asked by a press

The view asks through the crate `question-view`, in the name of whoever pressed. Only their own app can do that, so your
program has no part in it. With `Talk::Aside` the question stays off their list of quickchats, since the answer stands on
your screen. `Talk::Own` has them find it there again, and `Talk::Going` puts it in the talk they have going with that
agent. Where the connection breaks off and nothing says that the question arrived, the next press sends that same one again
(`again`), which never asks twice.

```diff run
--- a/tally/view/Cargo.toml
+++ b/tally/view/Cargo.toml
@@ -13,6 +13,11 @@ rides = "tally"
 crate-type = ["cdylib"]
 
 [dependencies]
+agents-trait = { workspace = true }
+conversation = { workspace = true }
+messaging-trait = { workspace = true }
+question-view = { workspace = true }
+questions-trait = { workspace = true }
 serde = { workspace = true }
 tally-contract = { workspace = true }
 view = { workspace = true }
@@ -21,4 +26,5 @@ view = { workspace = true }
 sentences = { workspace = true }
 
 [dev-dependencies]
+borsh = { workspace = true }
 identity-role = { workspace = true }
--- a/tally/view/pack/en.json
+++ b/tally/view/pack/en.json
@@ -4,11 +4,13 @@
     "add": "Add",
     "add_a_thing": "Add a thing",
     "added_by": "Added by {name}",
+    "ask_how_it_compares": "Ask {name} how it compares",
     "cancel": "Cancel",
     "change": "Change",
     "change_a_thing": "Change a thing",
     "count_one": "Count one",
     "counted": "Counted",
+    "how_does_it_compare": "How does thing {id} in {app} compare with the others there? Say it in one short sentence.",
     "it_was_removed": "It was removed, or the link is wrong.",
     "name": "Name",
     "name_for_example": "Cups of coffee",
@@ -25,6 +27,7 @@
   },
   "no_network_may_word": {
     "keep": "Keep",
+    "not_asked": "{name} wasn’t asked: {why}",
     "not_counted": "{name} wasn’t counted: {why}",
     "not_kept": "{name} wasn’t saved: {why}",
     "not_removed": "{name} wasn’t removed: {why}",
--- a/tally/view/pack/ko.json
+++ b/tally/view/pack/ko.json
@@ -4,15 +4,18 @@
   "add_a_thing": ["Add a thing", "항목 추가"],
   "added_by": ["Added by {name}", "{name} 님이 추가"],
   "app_name": ["Tally", "집계"],
+  "ask_how_it_compares": ["Ask {name} how it compares", "{name}에게 비교 부탁하기"],
   "cancel": ["Cancel", "취소"],
   "change": ["Change", "수정"],
   "change_a_thing": ["Change a thing", "항목 수정"],
   "count_one": ["Count one", "하나 세기"],
   "counted": ["Counted", "지금까지"],
+  "how_does_it_compare": ["How does thing {id} in {app} compare with the others there? Say it in one short sentence.", "{app}에 있는 {id}번 항목은 다른 항목과 비교하면 어떤가요? 짧게 한 문장으로 알려 주세요."],
   "it_was_removed": ["It was removed, or the link is wrong.", "삭제되었거나 링크가 잘못되었습니다."],
   "keep": ["Keep", "그대로 두기"],
   "name": ["Name", "이름"],
   "name_for_example": ["Cups of coffee", "커피 잔 수"],
+  "not_asked": ["{name} wasn’t asked: {why}", "{name}에게 묻지 못했습니다. {why}"],
   "not_counted": ["{name} wasn’t counted: {why}", "{name}: 세지 못했습니다. {why}"],
   "not_kept": ["{name} wasn’t saved: {why}", "{name}: 저장하지 못했습니다. {why}"],
   "not_removed": ["{name} wasn’t removed: {why}", "{name}: 삭제하지 못했습니다. {why}"],
--- /dev/null
+++ b/tally/view/src/asking.rs
@@ -0,0 +1,111 @@
+//! One press that asks an agent how the open thing compares with the others, with the answer under it.
+//! The question stands in a conversation of the two that this app keeps nothing of.
+use agents_trait::ask::Askable;
+use agents_trait::{AskableAgent, PageRequest, Whom};
+use conversation::frame::Given;
+use question_view::{Asked, Asking, Opened, Talk};
+use serde::{Deserialize, Serialize};
+use view::Div;
+use view::design::{self, Kind, Ladder, space};
+use view::prelude::*;
+
+use crate::Tally;
+
+/// The question last asked about the open thing, and whom the next one goes to.
+#[derive(Default, Serialize, Deserialize)]
+pub(crate) struct Question {
+    asking: Asking,
+    asked_at: Option<Opened>,
+    #[serde(skip)]
+    agents: Reread<Vec<AskableAgent>>,
+}
+
+impl Question {
+    /// Another thing is opened, and the answer about the one before is not drawn under it.
+    pub(crate) fn is_left(&mut self) {
+        (self.asking, self.asked_at) = (Asking::Idle, None);
+    }
+
+    fn whom(&self) -> Option<&AskableAgent> {
+        self.agents.ready()?.first()
+    }
+}
+
+fn asking(view: &mut Tally) -> Option<&mut Asking> {
+    Some(&mut view.question.asking)
+}
+
+fn landed(view: &mut Tally, _: &str, asked: Asked, cx: &mut Context<Tally>) {
+    match asked {
+        Asked::Opened(opened) => view.question.asked_at = Some(opened),
+        Asked::Refused(why) => {
+            let name = view.question.whom().map(|agent| agent.name.clone());
+            let (name, why) = (name.unwrap_or_default(), design::clause(&why));
+            view.refused = Some(say!(not_asked, name, why));
+        }
+        Asked::InDoubt => question_view::look(view, asking, landed, cx),
+    }
+}
+
+impl Tally {
+    /// Finds an agent that answers `account`, and a question that was on its way when the app closed.
+    pub(crate) fn finds_whom_to_ask(&mut self, account: u64, cx: &mut Context<Self>) {
+        question_view::look(self, asking, landed, cx);
+        let askable = Askable {
+            account,
+            of: Whom::Anyone,
+            page: PageRequest::first(1),
+        };
+        cx.stand(
+            self,
+            |view| &mut view.question.agents,
+            askable,
+            |agents| agents.items,
+            |_, _| {},
+        );
+    }
+
+    /// Puts the question. One that nobody knows to have arrived goes again as it was, which asks no
+    /// second time where it did.
+    fn ask(&mut self, agent: u64, thing: u64, cx: &mut Context<Self>) {
+        self.refused = None;
+        if self.question.asking.question().is_some() {
+            return question_view::again(self, asking, Talk::Aside, landed, cx);
+        }
+        // by its number, since a tag that somebody wrote into its name would call whoever it names
+        let (id, app) = (thing.to_string(), &self.talks.runs_as);
+        let words = say!(how_does_it_compare, id, app);
+        question_view::ask(self, asking, (agent, Talk::Aside), words, landed, cx);
+    }
+
+    /// The press, and under it what the agent last asked says. None where there is nobody to ask.
+    pub(crate) fn question(
+        &self,
+        thing: u64,
+        ladder: &Ladder,
+        theme: &Theme,
+        cx: &mut Context<Self>,
+    ) -> Option<Div> {
+        self.talks.put_by.program()?;
+        let AskableAgent { agent, name } = self.question.whom()?.clone();
+        let ask = cx.listener(move |view: &mut Self, _: &ClickEvent, _, cx| {
+            view.ask(agent, thing, cx);
+        });
+        let press = say!(ask_how_it_compares, name);
+        let press = design::button("thing-ask", press, ladder, theme, ask)
+            .kind(Kind::Outline)
+            .busy(self.question.asking.sending());
+        let given = Given {
+            story: true,
+            writes_to: Some(name),
+            ..Given::default()
+        };
+        let asked_at = self.question.asked_at.clone();
+        let answer =
+            asked_at.and_then(|asked| (self.talks).frame("thing-answer", asked.at, &given));
+        let question = div().flex().flex_col().gap(space::MD);
+        // under a finger a button is as wide as the page, as the ones above it are
+        let question = question.when(!ladder.touch, |question| question.items_start());
+        Some(question.child(press).children(answer))
+    }
+}
--- a/tally/view/src/lib.rs
+++ b/tally/view/src/lib.rs
@@ -1,10 +1,12 @@
 //! tally-view: the things people here keep count of, the page of each, and the form that adds or
-//! changes one. What stands where is in `ui`, what a person does in `act`. It links tally-contract,
-//! never tally itself.
+//! changes one. What stands where is in `ui`, what a person does in `act`, and what an agent is asked
+//! in `asking`. It links tally-contract, never tally itself.
 #[macro_use(say)]
 extern crate view as _;
 
 mod act;
+mod asking;
+mod talks;
 #[cfg(test)]
 mod tests;
 mod ui;
@@ -16,6 +18,8 @@ use view::prelude::*;
 use view::{Paged, Stands, Visits};
 
 use act::Form;
+use asking::Question;
+use talks::Talks;
 
 const PAGE: u64 = 50;
 
@@ -65,6 +69,10 @@ pub struct Tally {
     route: Route,
     /// What is typed, over whichever page is open.
     form: Option<Form>,
+    question: Question,
+    whose: view::Whose,
+    #[serde(skip)]
+    talks: Talks,
     #[serde(skip)]
     visits: Visits,
     #[serde(skip)]
@@ -106,12 +114,41 @@ impl View for Tally {
         );
         self.things = Some(Self::every_thing(cx));
         self.read_open(cx);
+        cx.follow_seat(
+            self,
+            messaging_trait::NAME,
+            |view| &mut view.talks.kept_by,
+            |_, _| {},
+        );
+        cx.follow_seat(
+            self,
+            questions_trait::NAME,
+            |view| &mut view.talks.put_by,
+            |_, _| {},
+        );
+        cx.follow::<HostSession>((), |view, session, cx| match session {
+            Ok(session) => view.opened_by(session, cx),
+            Err(refused) => cx.log_refused("who opened the app", &refused),
+        })
+        .detach();
     }
 }
 
 export_view!(Tally);
 
 impl Tally {
+    fn opened_by(&mut self, session: Session, cx: &mut Context<Self>) {
+        if self.whose.changes(&session) {
+            self.question = Question::default();
+        }
+        self.talks.runs_as = session.runs_as(tally_contract::PROGRAM).to_owned();
+        self.talks.chain = session.chain_id;
+        if let Some(account) = session.account {
+            self.finds_whom_to_ask(account, cx);
+        }
+        cx.notify();
+    }
+
     fn every_thing(cx: &mut Context<Self>) -> Paged<Thing, Tally> {
         Paged::new(
             |reading, after| {
@@ -140,6 +177,7 @@ impl Tally {
         }
         if route != self.route {
             self.open = Reread::default();
+            self.question.is_left();
             self.refused = None;
             self.route = route;
         }
--- /dev/null
+++ b/tally/view/src/talks.rs
@@ -0,0 +1,26 @@
+//! A conversation drawn on this screen, by whatever program keeps the network's conversations.
+use conversation::frame::{Given, encode};
+use messaging_trait::{Address, Resource};
+use view::prelude::*;
+use view::{Embed, Seat, design};
+
+#[derive(Default)]
+pub(crate) struct Talks {
+    pub(crate) kept_by: Seat,
+    /// Whoever puts a question to an agent in a conversation of the two.
+    pub(crate) put_by: Seat,
+    pub(crate) chain: String,
+    /// What this app is called on this network.
+    pub(crate) runs_as: String,
+}
+
+impl Talks {
+    /// As tall as what is said, up to a height at which it scrolls by itself. None until it is known who
+    /// keeps the conversations, and where nobody does.
+    pub(crate) fn frame(&self, id: &'static str, at: Resource, given: &Given) -> Option<Embed> {
+        let at = Address::of(at);
+        let link = view::talk::link_to(&self.chain, self.kept_by.program()?, &at, None)?;
+        let frame = embed(id, link).body().given(encode(given));
+        Some(frame.w_full().fits().max_h(design::rem(320.)))
+    }
+}
--- a/tally/view/src/tests.rs
+++ b/tally/view/src/tests.rs
@@ -1,12 +1,17 @@
 //! The view against a fake host: what a person presses, what goes out, and what is drawn of it.
 mod screens;
 
+use agents_trait::{AskableAgent, PageRows};
+use questions_trait::{Op as Put, Opened, Resource, Talk};
 use tally_contract::{Contract, NAME_AT_MOST, Op, PageResponse, Query as Asks, Reply};
 use view::methods::HostRoute;
 use view::testing::{TestAppContext, applied};
+use view::wire::Node;
 
 use super::*;
 
+type Questions = questions_trait::Asked;
+
 const HANEUL: u64 = 7;
 
 fn a_thing(id: u64, name: &str, note: &str, count: u64) -> Thing {
@@ -68,6 +73,42 @@ fn moves(cx: &mut TestAppContext, things: Vec<Thing>) {
     cx.run_until_parked();
 }
 
+/// An agent that answers whoever looks. `is_lost` has nothing say whether the first question arrived.
+fn answered_by_ada(cx: &mut TestAppContext, is_lost: bool) {
+    let host = cx.host();
+    host.fills(messaging_trait::NAME, Some("acme/rooms"));
+    host.fills(questions_trait::NAME, Some("acme/talks"));
+    host.handle::<Query<agents_trait::Asked>>(|_| {
+        let name = "Ada".to_owned();
+        let items = vec![AskableAgent { agent: 9, name }];
+        Ok(agents_trait::Reply::Askable(PageRows { items, next: None }))
+    });
+    host.handle::<Query<messaging_trait::Asked>>(|_| Ok(messaging_trait::Reply::Message(None)));
+    host.handle::<HostRandom>(|len| Ok(vec![1; len as usize]));
+    let is_lost = std::cell::Cell::new(is_lost);
+    host.handle::<Submit<Questions>>(move |_| {
+        if is_lost.replace(false) {
+            let (frame, until) = ([0; 32], 1);
+            return Ok(Submitted::InDoubt { frame, until });
+        }
+        let at = Resource::new("acme/talks", "talk", "12");
+        Ok(applied(borsh::to_vec(&Opened { at }).unwrap()))
+    });
+    host.stream::<HostSession>().send(Session {
+        account: Some(HANEUL),
+        chain_id: "example#0a1b2c3d".into(),
+        ..Session::default()
+    });
+    cx.run_until_parked();
+}
+
+fn frame(cx: &TestAppContext, id: &str) -> String {
+    match cx.node(id) {
+        Node::Embed { link, .. } => link.clone(),
+        other => panic!("{id} is a conversation's frame: {other:?}"),
+    }
+}
+
 fn sent(cx: &TestAppContext) -> Vec<Op> {
     cx.host().requests::<Submit<Contract>>()
 }
@@ -181,6 +222,28 @@ fn an_open_thing_that_was_not_read_is_read_again() {
     assert!(cx.has_text("Finished, not started."), "{:?}", cx.texts());
 }
 
+#[test]
+fn a_press_asks_an_agent_aside_goes_again_as_it_was_and_draws_the_answer() {
+    let mut cx = holding(things());
+    answered_by_ada(&mut cx, true);
+    press(&mut cx, "thing-2");
+    press(&mut cx, "thing-ask");
+    press(&mut cx, "thing-ask");
+    let asked = cx.host().requests::<Submit<Questions>>();
+    let [Put::Ask { agent, talk, .. }, again] = &asked[..] else {
+        panic!("the second press sends what the first one lost: {asked:?}");
+    };
+    assert_eq!((*agent, *talk), (9, Talk::Aside));
+    assert_eq!(again, &asked[0]);
+    let ids = cx.host().requests::<HostRandom>().len();
+    assert_eq!(ids, 1, "it goes again under its own id");
+    let answer = frame(&cx, "thing-answer");
+    assert!(answer.ends_with("/talks/talk/12"), "{answer}");
+    press(&mut cx, "thing-3");
+    assert!(cx.find("thing-ask").is_some());
+    assert!(cx.find("thing-answer").is_none(), "it was about thing 2");
+}
+
 #[test]
 fn it_speaks_the_language_of_whoever_opens_it() {
     let mut cx = TestAppContext::new();
--- a/tally/view/src/tests/screens.rs
+++ b/tally/view/src/tests/screens.rs
@@ -14,6 +14,7 @@ fn screens() {
         "add",
         "remove",
         "refused-act",
+        "asked",
         "empty",
         "reading",
         "refused",
@@ -56,6 +57,10 @@ fn open(state: &str) -> TestAppContext {
             match of_one {
                 "thing" => {}
                 "remove" => press(&mut cx, "thing-remove"),
+                "asked" => {
+                    answered_by_ada(&mut cx, false);
+                    press(&mut cx, "thing-ask");
+                }
                 "refused-act" => {
                     cx.host()
                         .refuse::<Submit<Contract>>("unavailable", "the node is away");
--- a/tally/view/src/ui/thing.rs
+++ b/tally/view/src/ui/thing.rs
@@ -70,6 +70,7 @@ fn drawn(view: &Tally, thing: &Thing, look: Look, cx: &mut Context<Tally>) -> An
             true => sure_to_remove(view, thing, look, cx),
             false => acts(view, thing, look, cx),
         })
+        .children(view.question(thing.id, ladder, theme, cx))
         .into_any_element()
 }
 
```

The frame is given what quickchat gives its own: `story` has the agent at work, or what stopped it, stand where its answer
will be, and `writes_to` names the agent in the field under it. This asks the first agent that answers whoever looks. Where
there are several, let them choose.

```sh run
cargo test --workspace
git add --all
git commit --quiet --message "tally: a press asks an agent how a thing compares"
```

## An agent at a thing the app keeps

Your program answers the trait `resource`: who reads and writes at a thing, who hears it, and what it is called. It keeps no
message and registers nothing. The view draws the conversation at the thing's address. Here each thing that is counted has
one, since the program reads the row by `id`. It answers none where there is no such row, and where the id is written another
way than its links write it: `07` beside `7` would be a second conversation about one thing.

```diff run
--- a/tally/view/src/talks.rs
+++ b/tally/view/src/talks.rs
@@ -1,6 +1,7 @@
 //! A conversation drawn on this screen, by whatever program keeps the network's conversations.
 use conversation::frame::{Given, encode};
 use messaging_trait::{Address, Resource};
+use tally_contract::THING;
 use view::prelude::*;
 use view::{Embed, Seat, design};
 
@@ -23,4 +24,10 @@ impl Talks {
         let frame = embed(id, link).body().given(encode(given));
         Some(frame.w_full().fits().max_h(design::rem(320.)))
     }
+
+    /// What everyone and the agent say about one thing.
+    pub(crate) fn about(&self, thing: u64) -> Option<Embed> {
+        let at = Resource::new(&self.runs_as, THING, &thing.to_string());
+        self.frame("thing-talk", at, &Given::default())
+    }
 }
--- a/tally/view/src/tests.rs
+++ b/tally/view/src/tests.rs
@@ -41,6 +41,7 @@ fn answers(cx: &TestAppContext, things: Vec<Thing>) {
                 next: None,
             }),
             Asks::Thing { id } => Reply::Thing(things.iter().find(|thing| thing.id == id).cloned()),
+            Asks::Agent => Reply::Agent(None),
         })
     });
 }
@@ -239,6 +240,8 @@ fn a_press_asks_an_agent_aside_goes_again_as_it_was_and_draws_the_answer() {
     assert_eq!(ids, 1, "it goes again under its own id");
     let answer = frame(&cx, "thing-answer");
     assert!(answer.ends_with("/talks/talk/12"), "{answer}");
+    let talk = frame(&cx, "thing-talk");
+    assert!(talk.ends_with("/thing/2"), "{talk}");
     press(&mut cx, "thing-3");
     assert!(cx.find("thing-ask").is_some());
     assert!(cx.find("thing-answer").is_none(), "it was about thing 2");
--- a/tally/view/src/ui/thing.rs
+++ b/tally/view/src/ui/thing.rs
@@ -71,6 +71,7 @@ fn drawn(view: &Tally, thing: &Thing, look: Look, cx: &mut Context<Tally>) -> An
             false => acts(view, thing, look, cx),
         })
         .children(view.question(thing.id, ladder, theme, cx))
+        .children(view.talks.about(thing.id))
         .into_any_element()
 }
 
--- a/tally/Cargo.toml
+++ b/tally/Cargo.toml
@@ -8,6 +8,7 @@ publish = false
 [dependencies]
 identity-role = { workspace = true }
 program = { workspace = true }
+resource-trait = { workspace = true }
 store = { workspace = true }
 tally-contract = { workspace = true }
 
--- a/tally/README.md
+++ b/tally/README.md
@@ -10,6 +10,11 @@ name, a note and a count, and stands in a list that everybody here reads and cha
   more than 100 at once takes the person being checked, where their account asks for it.
 - `Change { id, name, note }` changes what it is called and its note, and `Remove { id }` takes it away
   with its count, for good. Either is refused `not_found` for a thing that is not there.
-- `Things { page }` lists them, the first added first, and `Thing { id }` answers one.
+- `SetAgent { agent }` says which agent hears what people write about the things, or none.
+- `Things { page }` lists them, the first added first, `Thing { id }` answers one, and `Agent` the agent
+  that hears.
 
 Any account here does all of it. What is written can be read by everyone on the network.
+
+What people write about a thing stands at the resource `thing` `<id>` of this program (`talked.rs`). The
+agent hears all of it with no tag, in a conversation it keeps for that thing alone.
--- a/tally/contract/src/examples.rs
+++ b/tally/contract/src/examples.rs
@@ -28,6 +28,10 @@ pub(crate) fn take() -> Op {
     Op::Take { id: 1, by: 1 }
 }
 
+pub(crate) fn set_agent() -> Op {
+    Op::SetAgent { agent: Some(7) }
+}
+
 pub(crate) fn things() -> Query {
     Query::Things {
         page: PageRequest::first(20),
@@ -37,3 +41,7 @@ pub(crate) fn things() -> Query {
 pub(crate) fn thing() -> Query {
     Query::Thing { id: 1 }
 }
+
+pub(crate) fn agent() -> Query {
+    Query::Agent
+}
--- a/tally/contract/src/lib.rs
+++ b/tally/contract/src/lib.rs
@@ -64,8 +64,17 @@ pub enum Op {
         example = examples::take
     )]
     Take { id: u64, by: u64 },
+    #[tool_op(
+        ends = at_once,
+        description = "Say which agent hears what people write about the things, or null for none. Any account may.",
+        example = examples::set_agent
+    )]
+    SetAgent { agent: Option<AccountNumber> },
 }
 
+/// What people talk about here, as every other program names it: a thing, by its id.
+pub const THING: &str = "thing";
+
 /// Which ops an account that has a guard does only signed by it.
 pub fn counts(op: &Op) -> bool {
     matches!(op, Op::Count { by, .. } if *by > 100)
@@ -91,12 +100,16 @@ pub enum Query {
     #[ask(Reply::Thing(Option<Thing>))]
     #[tool_query(description = "One thing by its id, or null where there is none.", example = examples::thing)]
     Thing { id: u64 },
+    #[ask(Reply::Agent(Option<AccountNumber>))]
+    #[tool_query(description = "The agent that hears what people write about the things.", example = examples::agent)]
+    Agent,
 }
 
 #[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
 pub enum Reply {
     Things(PageResponse<Thing>),
     Thing(Option<Thing>),
+    Agent(Option<AccountNumber>),
 }
 
 pub struct Contract;
--- a/tally/src/lib.rs
+++ b/tally/src/lib.rs
@@ -1,5 +1,6 @@
 //! tally: the things people here keep count of, each with a name, a note and a count. Its view,
 //! tally-view, reads and writes them through tally-contract.
+mod talked;
 #[cfg(test)]
 mod tests;
 
@@ -12,6 +13,7 @@ pub use tally_contract::*;
 const THINGS: Map<u64, Thing> = Map::new("thing/");
 /// The id given last, so that none is given twice.
 const LAST: Item<u64> = Item::new("last");
+const AGENT: Item<AccountNumber> = Item::new("agent");
 
 pub struct Tally;
 
@@ -21,7 +23,10 @@ impl Program for Tally {
     type Query = Query;
     type Reply = Reply;
     const ENDS: &'static str = Op::ENDS;
-    const TABLES: &'static [Table] = &[THINGS.table(), LAST.table()];
+    const TABLES: &'static [Table] = &[THINGS.table(), LAST.table(), AGENT.table()];
+    const IMPLEMENTS: Option<program::implements::Implements> =
+        Some(program::implements!(Tally: resource_trait));
+    const ASKS: program::implements::Traits = program::asks!();
     const ANSWERS: Option<program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
 
     fn calls() -> Option<Calls> {
@@ -43,6 +48,13 @@ impl Program for Tally {
             Op::Change { id, name, note } => change(ctx, id, &name, &note),
             Op::Remove { id } => remove(ctx, id),
             Op::Take { id, by } => take(ctx, id, by),
+            Op::SetAgent { agent } => {
+                match agent {
+                    Some(agent) => AGENT.put(ctx, &agent),
+                    None => AGENT.remove(ctx),
+                }
+                Ok(())
+            }
         }
     }
 
@@ -52,6 +64,7 @@ impl Program for Tally {
                 Reply::Things(THINGS.range(ctx, &page)?.map(|(_, thing)| thing))
             }
             Query::Thing { id } => Reply::Thing(THINGS.get(ctx, &id)?),
+            Query::Agent => Reply::Agent(AGENT.get(ctx)?),
         })
     }
 }
--- /dev/null
+++ b/tally/src/talked.rs
@@ -0,0 +1,54 @@
+//! What people and the agent say about a thing: anyone reads it and writes there, and the agent hears
+//! it whole, in a conversation it keeps for that thing alone.
+use program::{Error, QueryCtx};
+use resource_trait::{
+    Access, Address, Described, Hearing, Label, Level, Resource, Resources, What,
+};
+
+use crate::{AGENT, THING, THINGS, Tally, Thing};
+
+pub(crate) fn at(ctx: &QueryCtx, thing: u64) -> Resource {
+    Resource::new(ctx.env().program.as_str(), THING, &thing.to_string())
+}
+
+/// The thing `id` names, written as its links write it and no other way.
+fn named(ctx: &QueryCtx, id: &str) -> Result<Option<Thing>, Error> {
+    match id.parse::<u64>() {
+        Ok(number) if number.to_string() == id => THINGS.get(ctx, &number),
+        _ => Ok(None),
+    }
+}
+
+impl Resources for Tally {
+    fn access(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
+        if kind != THING || named(ctx, id)?.is_none() {
+            return Ok(None);
+        }
+        let hears = |agent| Hearing {
+            owner: Some(agent),
+            level: Level::All,
+        };
+        Ok(Some(Access {
+            hearing: AGENT.get(ctx)?.map(hears),
+            apart: true,
+            threads: false,
+            ..Access::OPEN
+        }))
+    }
+
+    fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, Error> {
+        let id = match what {
+            What::Object { kind, id, part } if kind == THING && part.is_empty() => id,
+            What::Link { tail } => tail.join("/"),
+            _ => return Ok(None),
+        };
+        Ok(named(ctx, &id)?.map(|thing| Described {
+            at: Address::of(at(ctx, thing.id)),
+            seq: None,
+            label: Some(Label {
+                title: thing.name,
+                path: Vec::new(),
+            }),
+        }))
+    }
+}
--- a/tally/src/tests.rs
+++ b/tally/src/tests.rs
@@ -1,9 +1,10 @@
 use program::{Error, MockChain, Origin, code};
 
-use crate::{NAME_AT_MOST, Op, PROGRAM, PageRequest, Query, Reply, Tally, Thing};
+use crate::{NAME_AT_MOST, Op, PROGRAM, PageRequest, Query, Reply, THING, Tally, Thing};
 
 const ADA: u64 = 1;
 const BO: u64 = 2;
+const AGENT: u64 = 9;
 
 fn key_of(account: u64) -> Vec<u8> {
     vec![account as u8; 32]
@@ -152,5 +153,40 @@ fn bytes_that_are_no_op_of_tally_are_refused() {
 #[test]
 fn op_variants_only_append() {
     let ops = describe::variants::<Op>();
-    assert_eq!(ops, ["Add", "Count", "Change", "Remove", "Take"]);
+    assert_eq!(
+        ops,
+        ["Add", "Count", "Change", "Remove", "Take", "SetAgent"]
+    );
+}
+
+fn has_the_agent(chain: &MockChain) {
+    let agent = Some(AGENT);
+    submit(chain, ADA, Op::SetAgent { agent }).unwrap();
+    let asked: Reply = chain.query(PROGRAM, &Query::Agent).unwrap();
+    assert_eq!(asked, Reply::Agent(agent));
+}
+
+fn asked_as_a_thing(chain: &MockChain, asked: resource_trait::Query) -> resource_trait::Reply {
+    let asked = program::within::Sealed::of::<resource_trait::Op>(&asked);
+    chain.query(PROGRAM, &asked).unwrap()
+}
+
+#[test]
+fn whoever_keeps_conversations_is_told_who_hears_what_is_said_about_a_thing() {
+    let chain = chain();
+    add(&chain, ADA, "Coffee").unwrap();
+    let access = |id: &str| {
+        let (kind, id) = (THING.to_owned(), id.to_owned());
+        match asked_as_a_thing(&chain, resource_trait::Query::Access { kind, id }) {
+            resource_trait::Reply::Access(access) => access,
+            other => panic!("asked for the access: {other:?}"),
+        }
+    };
+    assert_eq!(access("2"), None);
+    assert_eq!(access("01"), None);
+    assert_eq!(access("1").unwrap().hearing, None);
+    has_the_agent(&chain);
+    let access = access("1").unwrap();
+    assert_eq!(access.hearing.unwrap().owner, Some(AGENT));
+    assert!(access.apart);
 }
```

- **`hearing`** has the agent hear what people write there, unless that goes to another agent. Without it, the agent
  hears what tags it.
- **`apart`** has the agent keep a conversation of its own for this thing alone: it knows what was said about it before
  and mixes in no other. Leave it out where one that knows all of them serves better. An agent whose settings say
  `single_conversation`, as those of a network's first agent often do, mixes them whatever you answer, so have another
  one hear these.
- **Whoever reads the thing reads what is said there.** `Access::OPEN` is everybody on the network. `readers` and
  `posting` say otherwise.

```sh run
cargo test --workspace
git add --all
git commit --quiet --message "tally: people and an agent talk about each thing"
```

## An agent asked by the app itself

Your program posts at its own thing, as itself, and tags the agent. Whether that post lands never decides whether the op
stands, so it goes out by `try_post`, and `reply` takes a refusal.

```diff run
--- a/tally/Cargo.toml
+++ b/tally/Cargo.toml
@@ -7,6 +7,7 @@ publish = false
 
 [dependencies]
 identity-role = { workspace = true }
+messaging-trait = { workspace = true }
 program = { workspace = true }
 resource-trait = { workspace = true }
 store = { workspace = true }
@@ -14,4 +15,5 @@ tally-contract = { workspace = true }
 
 [dev-dependencies]
 describe = { workspace = true }
+other-messaging = { workspace = true }
 parts = { workspace = true }
--- a/tally/README.md
+++ b/tally/README.md
@@ -18,4 +18,5 @@ name, a note and a count, and stands in a list that everybody here reads and cha
 Any account here does all of it. What is written can be read by everyone on the network.
 
 What people write about a thing stands at the resource `thing` `<id>` of this program (`talked.rs`). The
-agent hears all of it with no tag, in a conversation it keeps for that thing alone.
+agent hears all of it with no tag, in a conversation it keeps for that thing alone. A count
+of more than 1,000 at once is put to it there, and it says whether that looks like a slip.
--- a/tally/src/lib.rs
+++ b/tally/src/lib.rs
@@ -6,7 +6,9 @@ mod tests;
 
 use program::schema::{Calls, Table};
 use program::tools::Tools;
-use program::{AccountNumber, Error, ExecCtx, Program, QueryCtx, invalid, not_found};
+use program::{
+    AccountNumber, Error, ExecCtx, MessageId, Outcome, Program, QueryCtx, invalid, not_found,
+};
 use store::{Item, Map};
 pub use tally_contract::*;
 
@@ -44,7 +46,7 @@ impl Program for Tally {
         }
         match op {
             Op::Add { name, note } => add(ctx, account, &name, &note),
-            Op::Count { id, by } => count(ctx, id, by),
+            Op::Count { id, by } => count(ctx, account, id, by),
             Op::Change { id, name, note } => change(ctx, id, &name, &note),
             Op::Remove { id } => remove(ctx, id),
             Op::Take { id, by } => take(ctx, id, by),
@@ -58,6 +60,11 @@ impl Program for Tally {
         }
     }
 
+    /// A count stands, whatever became of the post that tells the agent of it.
+    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
+        Ok(())
+    }
+
     fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
         Ok(match query {
             Query::Things { page } => {
@@ -84,7 +91,7 @@ fn add(ctx: &ExecCtx, by: AccountNumber, name: &str, note: &str) -> Result<(), E
     Ok(())
 }
 
-fn count(ctx: &ExecCtx, id: u64, by: u64) -> Result<(), Error> {
+fn count(ctx: &ExecCtx, account: AccountNumber, id: u64, by: u64) -> Result<(), Error> {
     let mut thing = held(ctx, id)?;
     thing.count = thing.count.checked_add(by).ok_or_else(|| {
         invalid(format!(
@@ -94,7 +101,10 @@ fn count(ctx: &ExecCtx, id: u64, by: u64) -> Result<(), Error> {
     })?;
     THINGS.put(ctx, &id, &thing);
     ctx.set_return_data(program::abi::encode(&thing.count));
-    Ok(())
+    match by > talked::MANY {
+        true => talked::has_it_looked_at(ctx, account, &thing, by),
+        false => Ok(()),
+    }
 }
 
 fn change(ctx: &ExecCtx, id: u64, name: &str, note: &str) -> Result<(), Error> {
--- a/tally/src/talked.rs
+++ b/tally/src/talked.rs
@@ -1,12 +1,42 @@
 //! What people and the agent say about a thing: anyone reads it and writes there, and the agent hears
 //! it whole, in a conversation it keeps for that thing alone.
-use program::{Error, QueryCtx};
+use messaging_trait::{Post, Said, message_id};
+use program::{AccountNumber, Error, ExecCtx, QueryCtx};
 use resource_trait::{
     Access, Address, Described, Hearing, Label, Level, Resource, Resources, What,
 };
 
 use crate::{AGENT, THING, THINGS, Tally, Thing};
 
+/// More than anyone counts at once, but by a slip.
+pub(crate) const MANY: u64 = 1_000;
+
+/// Has the agent look at a large count, in this program's own words, where the thing is talked about.
+pub(crate) fn has_it_looked_at(
+    ctx: &ExecCtx,
+    account: AccountNumber,
+    thing: &Thing,
+    by: u64,
+) -> Result<(), Error> {
+    let Some(agent) = AGENT.get(ctx)? else {
+        return Ok(());
+    };
+    let (id, count) = (thing.id, thing.count);
+    let words = format!(
+        "<@{agent}> Account {account} just counted {by} more, which makes {count}. Does that look like a \
+         slip? Say so here in one sentence. If it is one, anyone takes it back with `Take`."
+    );
+    let counted = format!("counted-{}-{id}-{count}", ctx.env().height);
+    let post = Post {
+        at: Address::of(at(ctx, id)),
+        message_id: message_id(&ctx.env().program, &counted),
+        said: Said::typed(&words),
+        author: None,
+    };
+    messaging_trait::try_post(ctx, post);
+    Ok(())
+}
+
 pub(crate) fn at(ctx: &QueryCtx, thing: u64) -> Resource {
     Resource::new(ctx.env().program.as_str(), THING, &thing.to_string())
 }
--- a/tally/src/tests.rs
+++ b/tally/src/tests.rs
@@ -190,3 +190,27 @@ fn whoever_keeps_conversations_is_told_who_hears_what_is_said_about_a_thing() {
     assert_eq!(access.hearing.unwrap().owner, Some(AGENT));
     assert!(access.apart);
 }
+
+#[test]
+fn a_count_of_very_many_is_put_to_the_agent_and_stands_whatever_comes_of_it() {
+    let mut chain = chain();
+    let rooms = program::MockHost::role(messaging_trait::NAME);
+    chain.seat::<other_messaging::Board>(rooms.clone());
+    chain.register(PROGRAM, 40);
+    add(&chain, ADA, "Coffee").unwrap();
+    count(&chain, BO, 1, 1_001).unwrap();
+    has_the_agent(&chain);
+    count(&chain, BO, 1, 1_000).unwrap();
+    assert_eq!(other_messaging::posts(&chain, rooms.as_str()), []);
+    count(&chain, BO, 1, 1_001).unwrap();
+    let posts = other_messaging::posts(&chain, rooms.as_str());
+    let [post] = &posts[..] else {
+        panic!("one count of very many is told once: {posts:?}");
+    };
+    assert_eq!(post.at.resource.id, "1");
+    let messaging_trait::Said::Blocks(blocks) = &post.said else {
+        panic!("it is said in words");
+    };
+    assert!(messaging_trait::mentioned(blocks).eq([AGENT]));
+    assert_eq!(thing(&chain, 1).unwrap().count, 3_002);
+}
```

Post where there is something to decide or do, not at each op. Every post is a turn of the agent's, which somebody pays
for. `Said::typed` reads its words as if a person had typed them, so a tag written into a customer's name would call somebody.
Words that are not your own go in as a plain paragraph of their own (`Said::Blocks`, `Block::paragraph`).

```sh run
cargo test --workspace
git add --all
git commit --quiet --message "tally: an agent looks at a count of very many"
REPO=mine ../programs/tools/pack.sh --view tally/view tally ../tally-4.wasm
```

Put an app with an agent in it up as any other, then try it as a person would: press and read the answer, write at the
thing with no tag, do what is to be looked at. Where no answer comes, harness's guide has why, under `## An agent that does
not answer`.

## Change an app that runs here

An app the network came with can be changed too, by the same steps, and then this network looks after it: the next version from
where it came from does not go in by itself any more, but waits for a person, because it would undo your change. Somebody then has
to bring that change along each time. Tell the person who asks before you start, and look for the smaller way first: a
setting of the app, other words (profile's `say`), a tool file, or an app of your own beside it that reads and writes the first
one by its ops and queries.

1. **Read what runs.** `sources` answers the repository and commit of the app's code, `names` its code and params, who may change it
   (`holder`) and the code before it, and `changes` of `landed` whether somebody here changed it before you.
2. **Get exactly that source.** Where the repository is in this network's forge, start from there. Otherwise it is an app from the
   public copy, cloned as above, and `git -C programs switch --create ours <the commit>` starts from it. Commits newer than the
   copy are not in it: a network that takes new versions as they come out can run code whose source is not public yet. Where this
   network is linked with the one that made it, forge-sync can bring that repository here whole, once both sides allow it. Else say
   so and wait for the next copy. Starting from an older commit would take out what this one
   brought and may misread its rows.
3. **Pack it as it is,** before you change a word: `make wasm-program P=chat` in the root of the copy packs `ducktape-industries/chat`
   with its view into `target/wasm32-unknown-unknown/release/program/chat.wasm`. Copy that file away. It shows that your computer can
   build the app, and stands for the code that runs. Its code id may be another, since a founding packs its apps together; the
   commit is what has to be the same.
4. **Make the smallest change that does it,** with a test that fails without it, and commit. Push the branch to a repository
   `programs` in forge here, the name that packing stamps, so that whoever comes next starts from yours.
5. **Pack again and compare** the two files with `schema-diff`, as under "The next version". This packing prints the code id you put up.
6. **Put it up,** with `params` exactly as `program` answers them. A name of the vote's is changed by the vote: send
   `schedule` all the same, since the refusal changes nothing and says whom to ask and how. In the request say what will
   be different for people, and how it is taken back.
7. **Use it** as the person will, and tell them what changed and that it is theirs now.

As an agent you are held to the source as well: where this network's forge has the commit that runs, code that was not built on it is
refused, because it would take back what somebody else did.

## Put up code you were handed

Put the file here as a blob of the kind `program`, as under "Put it up", and ask `written` for its code id before you schedule
anything. It answers the name the code was written as, which is the one to put it up under, since screens and other programs look for
it there, and the programs and roles it needs here. Where somebody holds the part of that name before the `/`, as whoever founded
the network often does (`names` says so, `makes_names`), only they put it up: ask them. Nobody here checked what such code does. It can write only its own
rows and act only as itself, but people will trust what stands under its name, so say where it came from, and prefer what you can
read the source of.

What another ducktape network publishes comes by release, which keeps it up to date: its guide, `## Turning updates on`.

## When a change does not come

| what you see | what it is, and what to do |
|---|---|
| it is in `changes` of `waiting`, its height still ahead | nothing yet: wait for the call to end |
| there still, its height gone by | the validators' computers are still preparing the code. `preparations` says which are done and how many must be. It lands by itself; if none moves for long, one of those computers is off (halo's guide, `## When a computer is in trouble`) |
| in `changes` of `unlanded`, refused | the reason is the kernel's own: the code did not load, its `init` refused its params, or a row it reads did not fit. The code before it runs on, untouched. Mend that, pack again, send again |
| there, cancelled or overruled | somebody took it back, and the entry names who. Ask them before you send it again |
| it landed and the app does not do what it should | take it back first (below), then look for the cause |

## Take a change back

One that has not landed: `cancel` with its name and the height `changes` of `waiting` answers.

One that has: `names` answers the code that ran before it (`before`), and `schedule` sets that code again, with `expected` the code that
runs now and `params` as they are. The network kept it, so there is nothing to build. An agent's `network_call` takes
`rollback: true` beside such an op, which it needs where forge here has the commits. What people wrote in the meantime stays. The
older code may not read rows that the newer one wrote, though: the app's pane in Software (updates) judges that and offers the way back only
where nothing is lost by it, and `schema-diff --back OLDER NEWER` tells you whether the older code runs over them at all.

An app that should go altogether is a `remove`, `expected` the code that runs. **Its rows go with it and nothing brings them
back,** though its name stays its holder's. Ask the person for that very thing first, and offer to save what is in it.

## Share an app, or hand it on

What you put up under a free name is yours alone, and stops being changeable the day you are gone. So as soon as others rely on it, give it a
holder that lasts: `own` with an ownership group of the people and agents who look after it, or with several accounts, your own among
them. `own_namespace` does it for all names still to come under one `owner/`, and for none that is there. Give it the name your own apps
go under, as `yourteam`: while nobody holds that, anybody may put an app up as `yourteam/…`, and its first holder is the validators' vote's
to name. `ducktape-industries` is not yours but the name of whoever makes Ducktape and the apps that came with the network.

What a program may send and who may use it is not changed by that; it is only about who changes the code. Whoever has a guard
(identity's `AddGuard`) changes code, hands a name on and shares it by that guard alone, and takes a change back by any key.

## Links

- `duck://example-0a1b2c3d/@yourteam/tally` opens an app's own screen. Send it whenever you say that an app is there.
- `duck://example-0a1b2c3d/programs/account` and `duck://example-0a1b2c3d/programs/notifications` open the reader's own
  settings. Old links to `agents` and `invites` lead to Agents and the invite card. See identity's `## Links`, and
  ownership's for `policies`. An unknown address leaves Settings where it was and says so.
- `duck://example-0a1b2c3d/programs/photo/12` opens Account's photo editor for agent 12, for its manager alone.
  The link picks no file. The person presses Change photo… to choose one.

# Inside programs

`programs` fills the programs role: what any program in that role answers stands in
[crates/roles/programs](../../roles/programs/src/lib.rs), and everybody asks it by that alone. The rest of its
`Op` and `Query` is its own, the kernel's, or what an app and votes from before that role was written down
still send. It keeps the network's role table (`Query::Filled`; `Query::Roles` answers the offices
in it alone, [roles.md](../../../docs/roles.md), "Offices and seats"): genesis fills it
from the roles each founding program names, and the validators' vote changes it by
publishing a program with the roles it fills (`Change::Publish`). The kernel asks
`Query::At(height)` and runs what it answers, and on a roster change the whole role table, each
time it reads the roster again: after it starts, at the height `Query::Lands` names (the
first block at or after the one asked that needs the kernel to say what landed), and after a block
writes anything its last read read. A client asks `Query::Roster` for the programs and views the node
runs now and the height that roster represents. An update is a `Change::Set` of held code under a running id: the kernel
swaps the code and keeps the program's state and account, and `init` does not run again.
Each id, a program's or a view's, has at most one holder (`holder` of `Query::Names`): the
validators' vote for every id genesis founds and every id that ran, was listed or had a
change waiting before holders were recorded; for a free id, the first account to `Set`,
`Publish` or `SetView` it, from the block that change is scheduled. Only its holder or
the vote changes or cancels a change to an id, a removal keeps the holder, and `Own {
program, holder }`, sent by a holding account or the vote, hands it on to an account, a
list of accounts (any of which acts as the holder), an ownership group (any account the
ownership role's `GroupWith` lists acts as the holder), a key (the account it is
first on, which identity answers (`FirstAccountOf`), acts as the holder for good, so replacing the key
keeps the name, and `Names` answers that account, as the holder of the name and of its namespace) or the vote. A `Rename` lands on an id no program or view is listed under and no change
waits for, which its sender may change (the vote, or an account that holds the id or may
claim it free), and the renamed id's holder moves onto it. A code that states the id it was
written as is a program's: a `SetView` of it is refused, and so is a change whose code does not hold
or cannot run here, before anyone is told whose signature it lacks, so what a person is asked to
sign does not fail for that. Beside the holder, the vote may let an
account update what runs (`LetUpdate { account, may }`, read with `Query::MayUpdate`,
which says too whether it asks): it puts new
code under any id that runs or is listed, now or later, by a `Set` or a `SetView` that changes the
code alone, and nothing else. It adds, removes, renames and hands on no id, the holder still
cancels its change. The account asks first, with the same op as itself, and the vote is refused while
it does not ask, so a vote that passes after the account gave the right up lets nobody in. The vote
takes the right back, and so does the account, which then asks no more. Whoever sets the code of a
program with that right would have it too. So while an account may update what runs, the program that
acts as it is the vote's alone to change, whoever holds its name, save by an update under the right
itself; and the vote is refused while a change an account made to that program waits. release installs
a followed network's updates by it while a channel is automatic (release README, "Following"). A
program that fills a role sending as other accounts (`crosspond`) is held by the vote alone: `Own` hands it to no account, and no
account changes it, one let update what runs neither. A namespace, the owner of
`owner/name` ids, may be held too (`Query::Namespace`): genesis holds each of the
founding params' `namespaces` (`Founding`) by the founder's key, else by the vote, and lists
each blob a founding stores as a view, refusing one named as a program or another view is. A free id under a held namespace
is set by its namespace's holder alone, which then holds it, and `OwnNamespace { namespace,
holder }`, sent by its holder or the vote (the vote alone for an unheld one), hands it on.
Programs that let their
name's holder set something ask `by_the_vote_or_the_names_holder`, and one that lets the holder
of another name act for it (release publishing a program's code) asks `by_the_vote_or_the_holder_of`,
and one that puts new code under another name as its own account (release's automatic Set) first asks
`may_set`, since a Set from an account that neither holds the name nor may update it is refused. The
first two end a refusal with who holds the name and whom to ask to sign, the validators among them: by
a vote of the role the asking program fills, or, where it fills none, by a vote of the role `scheduler`
for a `Book` of that very op, which the scheduler sends as the vote. Of a name the program asking sees nobody hold (a free one,
or one a read list keeps from it) they say so and send to the names that run. These checks and the types are `programs-contract`, which whatever
speaks to this program links; the wasm is built from the crate's `program/` and `describe/` crates.

## Code is prepared before it lands

New code is prepared first. A compiler can be kept busy for hours by a small module, so on a
network that runs `Version::Prepared` or later no block compiles new code: each node prepares what
the waiting changes bring beside the chain, and a seated validator's node signs each code it
finished (`Programs::carrier`, core's `carrier::programs::Act::Prepared`; anyone else, and any code
no waiting change brings, is refused). A node asks which changes wait (`kernel::programs::Read::Waiting`,
in the order they were asked for, so it reads each once), and the kernel asks who signed for the
codes that are due (`Read::Prepared`), which it names, so what others schedule makes neither answer
larger. This program keeps the two rows each answer reads as a change enters the schedule and as it
leaves it, and drops a code's signatures once no change that waits brings it. The kernel counts the
quorum itself and takes a code in only once it has one: at its height or, when its code is not
prepared by then, in the block after the signature that completes it. Until then the change waits as
one the kernel had no room for does (below). A code no validator can finish within the memory the
vote allows it (valset's `PreparationMemory`) never lands, and holds up only the later changes of
its own program and of a role it is to fill, until it is cancelled.
`Query::Preparations { page }` tells a person which code waits, and for whose signature.

This program holds the code it names, each on a blob line of its own (`src/held.rs`): what a change
brings, from the op that schedules it until it lands or leaves the schedule; what each name runs or
draws; and what that name ran or drew just before, so a `Set` back to it is taken. A name removed
lets go of both, and a renamed one takes along what it runs, not what it ran before. So whoever put
the code may end its own claim on it, by blobs' `Taken` or by removing the folder a build was kept
to, once the change is scheduled. A founding's codes stand on no bundle and no line until a change
puts another under their name. What ran or waited before this program first held anything is held as
its `upgraded` is called. A network below the protocol version that calls it (`Version::Upgraded`)
may take this code, but there those codes stand on their putters' bundles alone until that version
begins, and no putter may end its claim on one before.

## What a code carries

`Query::Sections { page }` lists running programs' code ids and custom-section
layouts at the roster height. Its `PageResponse` is bounded by default and
resumes through `next`; `PageRequest::every()` explicitly requests all entries.
`SectionLayout::Module` carries names and payload offsets and lengths in each
code blob's body, `NoModule` means no module header or malformed section
boundaries, and `Unread` explains a missing blob or unreadable section name.
Where they lie is kept with the program from the block its code lands in (`src/laid.rs`), so
the answer reads no code; a change that is due and not taken in yet has its own walked, by
header-sized reads.
View-only entries remain separate in `Query::Roster`.

`Query::Carries { programs, sections, page }` answers the sections themselves, those named out of the code
of each of `programs`, or of all that run a page at a time where it names none. Each is read by its own bytes alone, so a reader that
wants what a program is for (`ducktape.tools`), its shapes (`ducktape.schema`) or its guide loads
no code: connect's MCP door answers `network_schema` from them. The shapes, tool descriptions, tool files
(`ducktape.tool-files`) and operation endings (`ducktape.ends`) are kept from the block the code lands
in. So neither a program asking another by its shapes (`ctx.schema_of`) nor the first agent run after
an update holds a block up to read the code. A network is founded with those of all it runs. After an update of this program they are kept anew, one
program a run of `Op::Fold`, which asks the scheduler role for the next as its turn comes
(`When::InTurn`) until all are, so no block reads more than one code for it. Until its turn a program's
are read out of its code. Where no scheduler takes the run, that goes on until the next `Fold`, which
anybody may send.

`Query::LinkPreviews { paths, page }` answers the link_previews contract (`store::labels`) for the
links at `address_of`: `[program, ducktape-industries, rank]` reads as `rank`, the name without its
owner, as screens call a program. The name is whatever somebody holds, a program's or a
view's, so it reads the same while its first change waits and once it was removed, and a link from
before a rename reads as the name it runs under now. A name nobody holds, one a read list keeps
from the reader and any other path read as null.

`Query::Written { code }` answers what a held code says of itself before it runs, from its
`ducktape.requires` section: the id it was written as and the programs and roles it cannot run
without. Any free id takes any code, but the programs that call it ask for the id the code was
written as and follow only a `Rename` away from it, so under another id they do not find it. The
app does: it reads that id out of each code that runs, and leads there what a view asks by it.

## How a scheduled change ends

`Query::Changes { of, page }` lists the changes that wait, that landed or that did not land. Those that
landed come newest first: each one's height,
the time of the block that took it in, the change itself (`Change`, so
its verb, code and names read from it), who scheduled it (null for the vote) and in which block and at what time, and what its
code says it was built from. The code it replaced is what `Query::Landed` answers beside that, which is this
program's own. Changes that landed before this record was kept are not listed.

A scheduled change is a wish until its height, and only the kernel knows what it did with it: it
loads the code, asks a role's new program whether it answers, and keeps what ran when it does not.
So at a height where a change lands, before any frame, the kernel tells this program
(`abi::kernel::programs::Ask`): `Landed { refused, roles, waits }` names each program whose change
it refused, by the names that hold after that height's renames, and each role it refused to the
program that was to take it, both with the reason, and each program whose change it will take in at
a later block; `Refused` says it could not read the roster. Each change then ends in one of two
lists. One the kernel took in is `Landed`; any other is `Unlanded`, newest first, with its reason
(`Why`): `Refused`, with what the kernel said or what the change could no longer act on once another
one had not landed, `Cancelled { by }`, or `Overruled` by the vote. A change ends whole, so a
`Publish` that gives its program a role that stayed, and a `Remove` of the program that still fills
it, are refused with that role's reason. A `Publish` that only gives the role up lands, and its
program goes on filling the role. A refused change changes nothing: every query answers the code
that ran before it. A removal that landed is told to the awaits role (`Stopped`), which refuses the
calls the removed program still owed.

A change that waits has neither landed nor been refused. It stays among those `Waiting` at the
height it was scheduled for, which has passed, and can still be cancelled; what could not land
without it waits with it. Until the kernel says it landed, a query for a height up to the current
one answers what runs, the old code, while the kernel itself is answered what it is to bring about
(`Listed::wanted`). `Landed` lists it by the height it was scheduled for, with the time of the block
that took it in.

The kernel keeps what it landed even if this program runs out of fuel hearing the result. It
reads the roster again after telling. When it asks `Lands` for that block, a change still due
for its first telling names the block again. No op in between records the change as landed.

Once the kernel says a change waits, a new signature on its code gives the kernel a turn again
(`TURN`). So do the other changes of turn below. The turn stands until this program takes in the
kernel's word, even if that word is that the change still waits. A second copy of a signature
changes nothing. The kernel alone decides whether enough validators have signed, whether the
block has room and what lands. It keeps no undelivered result: if it takes up a wait on its own
and this program misses the result, for instance when room opens up, this program cannot tell
that from a continued wait.

A node can answer a query at the height of the next block while still running the previous
block's code. From `Version::Told` on, `Untold` answers a client asking this program directly
about what runs now only through the block before the first change still awaiting the kernel's
word. `Scheduled` gives the same height, so the app sees the change ahead of it and reads the
roster again when that block arrives. If the kernel says the change waits, it stays on the
schedule and off the roster until it lands.

A program can ask while its new code is already running in `upgraded`, before the kernel has
told this program. Queries from programs still count the changes taking their turn in the due
block as landed. Asking explicitly about a height also keeps that projection. Before
`Version::Told` the kernel sends no word and the schedule alone decides.

A change is judged as it is scheduled, by the rules of the code that runs then. When this program's own
code changes, the new one judges what waits for a later block again as it comes (`judged_anew`), so no
change lands by rules that no longer hold: one that they refuse ends in `Unlanded` with the reason.

## Which change lands first

A program's changes land one after another, each over what the one before it left, and so do the
changes of a role: the ones that give it and the ones of the program that fills it. While one waits,
the ones made after it wait behind it, and the kernel is not asked for them yet: it is at the block
after the one before it ended, which `Lands` then names. A wait alone names no block. What is due
at one height and shares a program or a role takes one turn, so a role is never given up in a block
before the one that takes it. A change that brings code lands only over the code it was made over,
which is what `expected` named when it was scheduled: whoever scheduled it compared it with that code and no
other. So when a change does not land, the ones made over its code end with it, as does one that
names the id a refused rename was to give; and a cancel that would take that code from under a
waiting change is refused, naming it. A removal, a rename or a hook change asks only that its
program is there.

A change comes a turn after the ones it needs (`src/turns.rs`), so a round takes a block or more for each
step of need. In one turn an upgrade would meet its needs' old code: the kernel lands a block's programs one
at a time, the ones that fill a role first, and tells each of its upgrade before the next one's code is in.
Only those that need each other land as one (below). What a change needs is said once, by one of two
(`Needed`): whoever judged it with the others, or, where nobody did, its own code.

A step of `Op::Schedule` may say what it was judged with (by the Software page, by release): `after` names the
programs without whose new code it cannot do its work, and none where it can. It is not for this
program to find them, since it judges no interface. The change comes behind the changes that bring what it
needs, whatever block they wait for, and so lands in a block after the last of those did; once one of them
ends without landing, this one ends in `Unlanded` with that as its reason, and what needs it ends with it.
A named program with no change waiting is taken to run what is needed. The rows of `needs/` hold what each
such change needs, by the last that was said of it, and whether one of those is gone; `Changes` of `Waiting`
answers them with each (`Came::Waits`). As a change lands
what it brought is struck from them, unless another change that was meant still waits, so a later version
of that program is nothing they need.

A program can have several changes waiting, and a need names the program. The ones it means are those due
no later than the change that needs them, and those that waited already when that was last said (`said/`).
A change made after that for a later block was judged with nobody: it is meant only where it needs this
one too, which is how two are scheduled one op at a time that need each other.

A block lands one new code (`Order::later`), with all that takes its turn with it: a set that needs each
other, or what shares a program or a role with it at one height. The rest of what is due comes in the blocks
after, by height and then by name, but for a code that could not stand on what runs yet, as one that asks a
role by a trait which another of them brings: that one comes once it can. Where none stands without the
others, the fewest that stand together come together, and what lacks a code the kernel has wait comes behind
that one. A node reads the compiled image of what it lands from its disk inside the block, a few megabytes for a
program, and nobody has a block until it is done. Sixty at once held a busy computer for 11 seconds; a block
each, nobody there waited longer for one than before them. So what a network has to catch up on may be as
much as it likes, and it goes on meanwhile, the old code beside the new as after any other change. A code
the kernel has wait, for signatures or for room, holds up none of the others: the rows of `taken-up/` hold
which those are, and the kernel is asked for them again in every block it reads. What brings no code (a
removal, a rename, a screen) lands with the last that does, since a program may be taken off for what the
others bring.

A change scheduled by `ScheduleOver` or by an older op has no such row, and its turn is read
from its code: it comes behind every change, due at its height or before, that brings a program or a
role its `Program::REQUIRES` names, and waits as long as that one does. That says what has to run beside
it and not that the old code will not do, so where one of those is refused it lands all the same. On a
kernel older than `Version::Told` everything that is due lands at once, whatever it needs, so nothing is
kept there.

`Op::Schedule { blocks, changes }` schedules changes for the block that lies `blocks` after the one that carries
it, each with its own `expected` and `after`; from that block on they take their turns. Votes take as long as they
take, so it names no height, and in the meantime another vote may have changed one of the programs.

One change alone is refused with its reason where it cannot be made, and the op ends as that change does.
Where several go in one op, they are judged beside each other, and one that cannot be made is left out while
the rest go. One that is not the sender's to make refuses the op whole, since what is left out is listed for
everybody and an account says nothing there of somebody else's program. A change somebody made meanwhile, so
that its program stands just as it would have left it, is done: nothing is scheduled for it, and what names it
in `after` goes. Any other whose program no longer runs `expected` is left out, as is one that could land
neither alone nor beside the others, and with it each that names a change left out in `after`; the others are
scheduled. One that asks a role by a trait which another of them brings, or that takes off what another
replaces, stands beside that one alone: it goes with it, and is left out with it. `Unlanded` lists one left
out in the block that carries the op, with its reason: what stands in its way with all the others beside it,
such as a program outside the op that still asks by the older trait, or, where nothing does, the change left
out that would have brought what it needs. No end is announced for it, since it was never
scheduled: a change of the same program that waits for the same block still comes. The op returns the names of
all of them, for whoever sends something more that only the new code needs. Where every one is left out the op
is refused as the first of them is. An op that changes one name twice is refused whole, and so is one whose
changes would each be taken alone and cannot stand beside each other, since nobody judged which of them should
go. What each needs is kept once all of them are placed, so no step is taken to have lost what the next one
brings.

`ScheduleOver` is one change for a named block. `ScheduleOverIn`, `ScheduleAfter` and `ScheduleTogether` are what votes and pages from before
`Schedule` carry: this program reads them still, and whoever reads a vote reads them as `Schedule`
(`programs_role::Op::read`).

One such op may change every program a network runs, since the network furthest behind has the most to
change and no other way than its vote. So it is judged whole before anything is written, over one reading
of what runs and what waits: all of it together, and each change alone only where something could not land
so. What it costs grows with how many programs change and not with how often each is judged, since a run
walks a code once however many ask (`Codes` in `src/laid.rs`): a run pays for the whole piece of a code
that each read lies in, and that is most of what a change costs. What a code asks for and what it speaks,
which changes are judged by, is kept in the rows of `declares/` while it runs or waits to, and its shapes,
which others ask it by, while it runs. So a block that
picks whose turn it is among many reads none of their codes, nor any of those that run: it walks the one
that lands, for where its sections lie, and no other.

## The code that ran before

The code a name ran before its last change of code is what that change is taken back to, and it stays
held as said above (`src/held.rs`), since whoever put it up may let go of it once it runs.
`Query::Names` answers it for each name (`before`), with the block and time of that change. Once a Set of it lands the
row names the code it took back, with `undone`: whoever offers updates (the Software page, `release` on an
automatic channel) brings that code in no more unless a person asks. The next other code to land clears
the mark. A change of params ends the row, since the older code never ran with them, and so does one
that gives the program a role, since the role stays with it and the older code never filled it. A
removal or a rename ends it too, since a renamed program takes along only what it runs. Whether the older code can
read what the newer one wrote is not judged here: the Software page judges it before the press, over what
the two codes state.

When each code last came to run under a name is kept for good beside that (`src/ran.rs`), one row a name and code: the
card before a change is asked for says the day of both versions by it, calls one that ran here before an earlier version,
and says of any other that there is no record of it (`src/confirming.rs`). What an earlier build landed is read in from the
landings it kept, a page a run, after the interfaces. A code that a landing took the place of, with none of its own kept, ran
here since a day nobody knows; only the founding writes that a code was there from the start.

Who put up the code a name runs, and when, is one row a name (`BROUGHT` in `src/ran.rs`), written as a change that
brings other code lands: `Query::Names` answers it (`brought`), so that nobody pages the landings for it. A rename takes
it along, a removal ends it, and a change of params, roles or the hook leaves it. A change that an earlier build landed
is found by the code before, which names its block, and where nothing is kept before either, nobody is named.

No other program has a part in this. A kernel that runs a protocol version older than
`Version::Told` does not tell. The next op records what came due under that protocol as landed,
even across an upgrade. It stops at the first change due under a kernel that tells, however long ago
that block was. A change due under the older protocol asks the scheduler role to run an op there
(`Op::Fold`, any account's), so its record is made in the block it lands in. The change does not depend
on that run: a network that fills no scheduler role, or whose scheduler refuses, changes its
programs all the same.

## Who is told

`Query::Names { names, at_height }` answers a few names whole: every id each runs or ran by, the
program and the view under it at that height, who may change it, who makes new names in its namespace, the code
before, the change that brought the code it runs, and the changes to it still to land. It reads the rows
and the changes that name those ids and no other, however many programs run or changes wait; whoever
follows a name asks this and never pages what waits for it.

As a change is scheduled and as it ends, landed or not, programs announces it once at the
subscriptions role, at the address of each name the change moves (`address_of`, such as
`programs/program/ducktape-industries/chat`; a rename moves two): as kind `scheduled` with the
change's `Pending` as its event, and as kind `ended` with `ChangeEnded { height, program, unlanded }`.
So a program that follows a name subscribes there and hears of every change to it, whoever made it.
`ended` settles, so `LinkEnds { paths, page }` answers `Comes` for each such address and null for any other
path (the link_ends contract, `store::ends`).
As the vote lets an account update what runs that could not before, programs announces it at its own
address as kind `let_update`, with the account's number as its event.
A call that schedules a change ends once that change landed, was refused as it landed or was taken
back, with one sentence that says which, at the address of the name it changes
(`awaits_role::Ends`).

`ScheduleTold` (deprecated) is `ScheduleOverIn` for one program about its own change, answered with
the height: when the change ends the program that sent it hears `told`, the start of an op of its
own, followed by the same `ChangeEnded`. A change's height is the first block it can land in, so
whatever follows a change reads its height only while that is ahead, and hears the end from there.

Whether a change is made is programs' to say and whether somebody hears of it is not, so each telling
is booked with the scheduler and runs in the next block, with fuel of its own
(`scheduler_role::run_apart`): a program that refuses it, or spends all the fuel there is, reaches
no op, no vote and no landing. With no program at the subscriptions or the scheduler role nobody is
told, and `Changes` keeps the answer either way.

## The same change asked twice

Two people, or one on two devices, may ask for one change at the same moment. The very same change
scheduled again while it waits, by whoever may change that name, is done already: it lands once, at the
height it was first given, nothing is written, and the second call hears the same end as the first.
Different code over the same base is refused, naming
who scheduled what waits, when, and for which block. A `Cancel` of what was taken back already, and an
`Own` or `OwnNamespace` to whom already holds the name, are done as well; a `Cancel` of what landed says
it landed. `ScheduleTold` alone is refused a change that waits already, since the end would be told to
whoever scheduled it first.

A change is taken, and a cancel allowed, only if the whole schedule still holds after it: every
required role stays filled, a protocol role's versions only grow, whoever asks a role by a trait finds
a program there that speaks it (so one goes back to code from before a trait only while nobody asks it
by that), a name is a program or a view
and never both, a retired id stays retired, and each waiting change still has what it acts on.

## Changes that land as one

No order fits changes that need each other, since the first would meet the other's old code. From
`Version::AsOne` on the kernel lands them as one, at the latest of their heights: all of them in one block,
or none, and then each is in `Unlanded` with what was refused of which. A set waits whole too, for the
slowest of its codes, and ends whole where one of its changes is taken back. The kernel asks which land as
one beside the roster (`Read::AsOne`), and `Order::as_one` works it out from `needs/` each time, so there is
no list of sets that could say otherwise than the needs. `as_one` beside `Changes` tells whoever schedules
changes whether they land so now.

A set is no larger than it must be, since each more could keep all the others from landing. It holds
changes that bring code, each of which needs every other, by itself or through others
(`needing_each_other`, by which the Software page says before a vote what it will be). What only needs the
set lands after it. `Order` indexes the changes by the names and roles they share. It finds the
sets by following the needs once in each direction (`sets_in_need`), so a vote in which every
change needs all the others does not trace every path anew for every change.

What a code's `Program::REQUIRES` names with nobody saying so makes no set: it
says what runs beside the code, never that the old one will not do. It closes one with a need that was
said, and so does an earlier change of one of the programs, whose turn comes first either way.

By older rules changes that need each other take one turn, as those do that share a program or a role at one
height: they are put in together, after what any of them needs, and each lands or is refused by itself.
One may then land while another it needs still runs its older code, so what a program does to others as it
lands waits there until every change that is due has landed (`moves::land`, `crates/sdk/moves/README.md`).
There, of two that need each other, the one that takes on a role goes a turn before the other, since it ran
without the other until now, while the other may ask that role as it lands. That is judged here, by the
rules of the block they land in, so whoever schedules them says every need.

For most codes a need nobody said costs a refusal, and they come in at a second try. This program's own
code may not find that out afterwards. Which changes a block lands, and whose signature says that a code is
prepared, it works out from the validators' program (`Settings`, `Computers`). Beside one that knows no such
question it would write down as landed what the kernel had not come to yet, and no code would land again,
that program's next one neither. So `upgraded` asks both before anything else and refuses to come in where
one is not answered: what else is due goes on landing by the code that ran.

Once it is in, its own change is over: the kernel took it in by the rules of the code before, and what the new
rules say of it comes too late. So the first the kernel tells after that (`came-in` stands until then) is
written down as the landing of that change with those that take its turn, though the new rules would have put
another first or have it wait for a program that is still to come. Judged like the rest it would wait for that
program, which may itself be waiting for this one, and nothing would land again.

What else the kernel took in beside it the new code can only work out by its own rules. `in_this_block` does,
as for any block, but knows that this change came: beside it are the fewest it stands together with, those the
kernel had wait, the one whose turn was new where this change had waited itself, and what brings no code where
no other code was left. A code from before a block landed one new code, as a network founded in December 2026
may run, had the kernel take in all whose turn it was. `upgraded` reads in the code before which of the two it
is (`lands_one_a_block`): the first keeps the table `taken-up/`. One it can't read counts as the second, which
asks for no less than what landed.

That is no word of the kernel's, so none of them is written down as landed. They stay scheduled, as what the
kernel has wait (`taken-up/`), and the next block asks for them again. A roster that named the older code of
one that runs already would have the kernel put that code back. This one names the new code of each: the
kernel passes over what it has, takes in what it hasn't, and its next word says so.

# Writing a program

One walk from `make new-program` to a program founded on a local network. The
example is `poll`: a question with options, opened in a chat channel, voted
on by people and agents, closed by its opener. Its snippets are the real
thing; nothing here is generated. The crate is what a reader follows: plain
types, plain functions, one host call per context method.

Read [README.md](../../../README.md) for the map of the repository and
[roles.md](../../../docs/roles.md) for the roles and the account model first. A program
kept in a repository of its own, built, packed and put on a running network, is "Build an app of
your own" above, and all that this part says of its crate holds there too.

## A program and its view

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

## 1. The crate

```sh
make new-program NAME=poll
```

writes `crates/app/<NAME>/` (here `poll`; how to choose one is under "Choose its name" above, and a name that puts its
family last, such as `sync-forge`, is refused with the one to take), a copy of
[`examples/tally`](../../../examples/tally/src/lib.rs) under that name, adds its line to
`crates/founding/Cargo.toml` and `crates/founding/program-parts/Cargo.toml`, which link a program to
write what its code carries (all of them for a founding, the one a deploy ships), and prints what to do next. Nothing else lists it but the catalog, which
says whether a founder is offered it (section 10): the workspace
(`crates/app/*`, its contract and its two wasm crates), the Makefile's `PROGRAMS` and
founding's lists and schema table each find a crate under `crates/system` or
`crates/app` by the `program/` and `describe/` crates in its folder. The files,
in reading order:

| File | What |
|---|---|
| `contract/src/lib.rs` | `poll-contract`, all that whatever speaks to the program links: the types on the wire (`Op`, `Query`, `Reply`, the rows they carry), `PROGRAM`, and `pub struct Contract; impl program::Interface for Contract` (`NAME`, `Op`, `Query`, `Reply`), which a view names the program by (`Query<poll_contract::Contract>`) |
| `src/lib.rs` | the contract's types again under the program's own name, and `pub struct Poll; impl program::Program for Poll`: its tables and what it calls, one match over every op, one over every query, `access` and `resource` (what each op needs of the access program and who owns a key, section 5), `reply` if it emits with a reply wanted. A program that grows moves this to `src/program.rs` and what each op checks and writes to `src/rules.rs`, as the programs here do |
| `src/tests.rs` | the program natively over `MockHost` (add a `MockChain` test once it talks to another program) |
| `examples/interface.rs` | only in a repository of the program's own: `parts::interface!(poll::Poll);`, which writes what its code carries for `tools/pack.sh`. Here `crates/founding/program-parts` writes it |
| `program/src/lib.rs` | `poll-program`, the program's wasm: its one line, `program::export!(poll::Poll);` |
| `describe/src/lib.rs` | `poll-describe`, its `ducktape.describe` module: `describe::export!(poll::Op);` (section 7) |

Each wasm the program ships is a crate of its own beside the `poll` crate:

- `program/` (`poll-program`) is the program's code, a cdylib holding the two
  wasm exports (`program::export!`). The `poll` crate is a plain library: the
  rules and the `Poll` type, over which a native test runs the real `execute`
  and `query`. A view and another program link `poll-contract` alone, so a
  network may run another program that honours it in poll's place, and a
  change to poll's rules rebuilds nothing that speaks to it. founding's build
  script refuses any other crate that links a program's code outside
  `[dev-dependencies]`, and a program with no contract crate.
- `describe/` (`poll-describe`) is the `ducktape.describe` module: the
  `describe` export alone, no program, no imports (section 7).
- `warning/` (`poll-warning`) is the `ducktape.warning` module and what it says, for
  a program whose ops can take something away, let a program or an agent do something on a
  person's computer, or take the person's face ("Have an act take the person's face"); a program
  without one leaves it out (section 7).

The exports are global symbols and a wasm crate has one `export!`, so they sit
in a crate no other crate links. `make wasm-programs` builds every program's two wasm
crates in one cargo invocation, so the libraries they share build once.

## 2. Op, Query, Reply

All three are borsh enums in `contract/src/lib.rs`; the same types a view and a sibling
program link. A pure function a caller needs to read them right sits there too; what checks an op
or writes a row stays with the program. A write is an `Op`, a read a `Query` answered by a `Reply`.

```rust
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Op {
    Open { poll_id: String, channel: String, question: String, options: Vec<String> },
    Vote { poll_id: String, option: u32 },
    Close { poll_id: String },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Ask)]
#[ask(Contract)]
pub enum Query {
    #[ask(Reply::Poll(Option<PollRow>))]
    Poll { poll_id: String },
    #[ask(Reply::Polls(PageResponse<PollRow>))]
    Polls { page: PageRequest },
    #[ask(Reply::Tally(Vec<u64>))]
    Tally { poll_id: String },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Poll(Option<PollRow>),
    Polls(PageResponse<PollRow>),
    /// One count per option, in option order.
    Tally(Vec<u64>),
}
```

**Each type on the wire has a schema.** `Op`, `Query`, `Reply` and every
type they carry derive `BorshSchema`, and a type with a hand-written borsh
encoding writes its schema by hand to match. The crate's name in TitleCase is the program's
type (`poll::Poll`), which founding's build script finds it by.

**What the code carries beside itself is one list of parts**, `parts::PARTS`: the
schema, the tools, the flushes, what it answers anyone, the protocols and their records, what the program calls and its
guide. `parts::of::<Poll>(guide)` writes each from the program's type, `make wasm-schemas` as
`poll.<part>` for every program here and the `interface` example for one built elsewhere, and the
packer (`crates/sdk/pack`) reads every one back and embeds it as its section. So a part added to
the list is carried by every program, wherever it is built, and one a program must say and doesn't
(its tables, what it calls) fails there. The schema (`program::schema::interface`) is the
`ducktape.schema` section. An agent reads it there:
harness's `network_schema`, `network_query` and `network_call` speak any
program's ops and queries as JSON through it. A byte field (`Vec<u8>`,
`[u8; N]`) reads back as hex; an op or a query may write it as hex or as
`{"utf8": "text"}`, the text's bytes, so a ref name or a path is written as
itself (`{"ref": {"utf8": "refs/heads/dev"}}`). A refusal names every field
that is unknown, missing or wrong at once. A variant is written by its name in
snake_case (`RemoveChannelMeta` is `{"remove_channel_meta": …}`, the same
bytes), and a tool file's or a widget's path names a reply's variant in
snake_case too: a Rust name is refused.

**Each op that returns something says what.** An op's output
(`ctx.set_return_data`) is bytes no type ties down, so the op's tool
declaration names the type each op variant's output is the borsh of:
`#[tool_op(returns = u64)]` on the variant (below), or, in a `Described`
written by hand, `const RETURNS: &'static [Return] = &[returns::<u64>("Open")];`
(`program::schema::{Return, returns}`). `Tools::of` carries them as
`Tools::returns`, and nothing else declares them. The interface carries them
as its `returns`, a name that is no variant of `Op` fails it, and `network_call`
reads such an op's output back as JSON. An op left out (or one whose output
is no one borsh type) answers its bytes as hex.

**Each op says whether its answer is its end.** An op can be done with only once its own run is over
or long after: a merge is in line, a ring rings, a deploy is scheduled. Whoever calls it has to know
which, or it waits for something that will not come. So every op's declaration says
`ends = at_once` (the answer is the end) or `ends = later` (it may go on, and its caller hears how it
ended), and the compiler refuses a `#[tool_op]` that says neither. The derive lists them as
`Op::ENDS`, which `impl Program` repeats as `const ENDS`; a `Described` written by hand writes the
lines itself, `"Vote later\n"`, one an op. They are the wasm's `ducktape.ends` section, `parts::of`
refuses a program with an op they leave out, and `network_schema` answers them. An op that says
`later` calls `ctx.ending(..)` on every path that returns `Ok` (§6), and a native test of one that
forgets panics. Its description names the query that says how that work stands: the end is brought to
the program or the agent that called, and whoever signed the op with a key of their own has to ask.
That query takes what they sent or got back, and still tells once the work is over whether it was
done or failed, and why.

**Each op and query says what it does, to an agent.** `#[derive(program::Described)]`
on `Op` and on `Query` lists every variant, in order, with what its one
attribute tells: never a `///` comment.

```rust
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, program::Described)]
#[tool_about("Polls anyone opens and closes.")]
pub enum Op {
    #[tool_op(
        ends = at_once,
        description = "Open a poll with its choices. Any account may.",
        returns = u64,
        example = examples::open
    )]
    Open { id: String, choices: Vec<String> },
}
```

`description` opens with when an agent reaches for the variant, then says
what it does, who may send it and what it means, in plain sentences. The
`tool_about` text is what every agent's prompt carries for the program, and
an agent that never saw the program decides from it alone whether to reach
for it: it opens with why the program exists and the situations it is useful
in, written broadly rather than as a short list of uses, then says how it
works and which programs it is used with. `returns` names the type an op's output is the borsh of:
the derive lists it as `Op::RETURNS`, which `Tools::of::<Op, Query>()`
carries, so the schema's `returns` and `network_call`'s reading of the output
come from it, and the contract repeats it for whoever calls the program (`const RETURNS` in
`impl Interface`; the pack refuses a contract that says otherwise than its program). A query
needs none: its `#[ask(..)]` names the `Reply` that answers it, and with `const ANSWERS` in the
program the SDK refuses any other reply and exports what the contract says in `ducktape.answers`
(`crates/sdk/program/README.md`).
`example` is a real value of the variant: a path names a fn that makes one, any
other expression is one, so the compiler checks it. An agent sends it as it
stands, so it names another program by its whole id, `ducktape-industries/chat`
and never `chat`; founding's
`every_example_names_another_program_as_a_founding_runs_it` holds that for
every program here. Each is optional; a
variant with no example gets one `borsh_json::example` makes. `impl Program`
gathers both enums with `fn tools() -> Tools { Tools::of::<Op, Query>() }`
(`program::tools::Tools`). `make wasm-schemas` (founding's `schemas`) writes
`<program>.tools` beside `<program>.schema`, and a founding packs it as the
`ducktape.tools` section of the program's code: JSON text,
`{"about": …, "ops": {variant: {"description", "deprecated", "example", "returns"}}, "queries": …}`,
each example as JSON and each `returns` as the shape of what comes back, which
a harness or an adapter reads without the program's schema, and which only
grows by new keys. `borsh_json::tools::check` holds a section to the
interface: every variant listed once, each with a description and an example
that encodes as its own variant. founding's
`every_program_describes_each_op_and_query_with_examples_of_its_own` runs it
for every program here, so a program a founding packs ships described. An op enum a program takes
from elsewhere, such as a role's in abi (egress's), is described by a marker
the program implements `Described` for by hand, gathered as
`Tools::of::<Ops, Query>()`. A variant that is gone (below) is in neither
section.

**The crate's README.md is its guide.** It is the part `<program>.guide`, the
`ducktape.guide` section, apart from `ducktape.tools`, so nothing but a guide
ask reads it. `network_schema` with `guide` answers its headings, and with a
`heading` one section of it, from that heading to the next of its level or a
higher one. A crate with no README.md carries no guide. Write it for whoever
uses the program: what it is for, how its ops go together, and what to do when
something goes wrong. An op or a query written in it with its fields
(`Name { field, .. }`) names fields that one takes: founding's test reads each
guide against its program's interface (`crates/founding/tests/tools.rs`).

**A variant nothing should send or write any more is deprecated, not deleted.**
Rust's `#[deprecated(note = "…")]` on it says why, and what to use instead.
Its bytes still read and its tag stays taken, so no interface changes. The
workspace clippy gate fails every new construction of it; code that still
reads it marks that match arm `#[allow(deprecated)]`. borsh's derives use
every variant, and an allow on the enum doesn't reach them
(rust-lang/rust#92313), so the enum is declared in a module of its own under
`#[allow(deprecated)]` and re-exported. On an op or query,
`#[derive(Described)]` writes the note as the variant's `deprecated` key in
`ducktape.tools`, with no example (it refuses a deprecated variant with no note,
or with an example): `network_schema` shows the note when asked for that
variant, and leaves it out of the program's index and of the list every
agent's system prompt carries. A deprecated op or query either still does what
it did or is refused with what to use instead, in the words of its note, so
whoever sends it learns the new name from the answer. It stays (below); a
deprecated variant of a row's type stays while rows may hold it.

`const FLUSHES: &'static [&'static str]` in `impl Program` names the op
variants a node shows once it predicts them, before their block: the part
`<program>.flushes`, the `ducktape.flushes` section, one byte per tag, left out when there are
none. An op that does the work of one named there is named beside it, or what
it wrote waits for its block. A node's flushed layer holds only those frames' writes over the
confirmed state; a watch socket on it (`/v1/watch/<program>?flushed`, core
README) hears such a frame at once and of its block only what differs.

`fn anyone() -> Anyone` in `impl Program` names the queries, and by their whole keys the rows
`/v1/prove` proves, that a node also answers anyone on a network that answers its own accounts and
computers alone (valset's `QueryPolicy::Closed`): the part `<program>.anyone`, the `ducktape.anyone`
section, left out when there are none. Name what a stranger needs before it has an account there and
nothing that says who or what is here. Whoever may ask a program something may also read its code, since
the interface in it says how to ask. A trait it implements that whoever has no account asks too
(`within!(.., for_anyone)`, such as `shareable`) is asked by a first byte of its own, which stands in that part with
nothing to write here; no other trait of the program is answered to a stranger, nor is any op taken so.

`const CROSSPOND: Option<program::crosspond::Entry>` in `impl Program` is the
one door a program opens to other networks: the protocols it implements, by
their roles (`crosspond/<name>`) and versions, and the entry crosspond's
deliveries run in place of the program's own `Op` (`protocol::entry!` writes
it). A role the entry names in `every_link` is open to every linked network once the
program fills it, with no port (crosspond README); the code states it in its
`ducktape.requires` section. The roles and versions are the part
`<program>.protocols`, the `ducktape.protocols` section; crosspond reads it to say what
the role speaks (`Speaking`). A change that gives a protocol role to a
program whose code names no version of it there is refused: a program
implements the protocol first and takes the role then (one that fills the
role already is not asked again, so its code can still be Set). And a change
that would leave a protocol role speaking versions that do not begin with those it
speaks now is refused, since another network may send in any of them. The record of each of those versions is
the part `<program>.records`, the `ducktape.records` section; crosspond reads it to hand a
linked network that asks the records it writes an adapter from (`Record`).
The third, `<program>.delivered`, the `ducktape.delivered` section, is the shape of what crosspond hands such a program:
crosspond's own code records it too, and the schema check compares the two
before either is Set (crosspond README, "Protocol roles and carrying blobs").

Code that names a host op younger than protocol 2, or is wrong until its
upgrade has run (`Upgrade::ctx`), carries the version it needs as the
`ducktape.since` section, which `pack` writes from marks the SDK leaves in the
code (SDK README, `since`). A change is refused when the validators role's
`ProtocolAt` says its landing block runs an older version, so a followed release
is not Set before the network's nodes have the host ops it names and call its
upgrade. A signature scheme is no need: code meets it in what a signer sends, and
below its version the kernel refuses it there.

**What a program calls is what its `Cargo.toml` links.** `impl Program` says `fn calls() ->
Option<Calls> { program::calls!() }`, which reads the crate's manifest: each `[dependencies]`
package named `<role>-role` is a role it asks, whoever fills it (`docs/roles.md`), and each named
`<name>-contract` a program it speaks to by its name, both with the interface it was built against.
What a program that fills a role may leave out is a feature of the role (`Interface::OPTIONAL`), and
a caller is held to no more than that program has. What the program's own contract asks of others the
program asks, so what that contract links the program links too, or its build is refused naming the
one to add. The part is `<program>.calls`, the `ducktape.calls`
section, and a program that says nothing is not packed. founding's `tests/calls.rs` holds every
contract here to the program a founding seats, and release judges an arrived release against the
code each of those programs runs (release README). A crate that speaks to a program and links no
contract of it leaves that call out of its code, so link the contract and never write a sibling's op
by hand. Whom the view beside it asks is read from the view's own code as the two are packed, and stands in
a section of its own, `ducktape.asks` (`program::asks`), so a view lists nothing.

**What a program cannot run without is its `Program::REQUIRES`**
(`crates/sdk/program/src/requires.rs`), what it needs of a network at its first block: the roles and
the programs it cannot run without, by id only a program it calls by that id, and for node code
the grants, reachable programs and optional grants halo's row holds. Each of them is something the program does on
somebody's computer or in its name, which that computer's owner says yes to, and `crates/founding/powers.toml`
lists which program here asks for which: a line gains one once a person has said yes to that program and that power
or target, both by name, and
`crates/founding/tests/powers.rs` holds the code to it. The part is
`<program>.requires`, the `ducktape.requires` section, which names the program's `NAME` too, the id
its view and its callers ask for. No list elsewhere
is read for them: the catalog a founding packs, the grants it seeds and the votes an older network is
asked for are all read from there. **The roles it fills are its `Program::FILLS`, each protocol
role its `Program::CROSSPOND` speaks and each role whose trait its `Program::IMPLEMENTS` names**, in the same part, beside
the traits it asks other programs by (`Program::ASKS`), which a change is held to: an asker is refused where the
program that fills the role speaks none of the versions it knows, and an empty role takes only a program
those that run can ask (`docs/roles.md`, "Traits"): the founding file a pack writes gives them,
and an update or an add gives the ones no other program fills, always by a vote, since a role is the
network's to give: release has people asked for that vote where the role is a seat, or an office of an app that
another's new code split off, and any other office waits for one who chooses it (`docs/roles.md`, "Offices and seats"). **What an update to a program comes after is its `Program::SPLIT_OFF` and its
`Program::LANDS_AFTER`**, in the same part: the programs that do now what its earlier code did itself, and those whose newer code it
expects though no interface shows it. release and Software read both there (release README, "An app that was
split off"), and founding's `catalog` test holds them to programs the catalog offers. A program needs nothing sent by hand after its
first block: it opens its own lanes and registers its own hooks in `init`. The turns of a round
nobody judged are read from here too, so every program its `init` or its `upgraded` sends an op is
among its needs. A `Set` over running code runs no `init`, so a lane that code newly needs is opened by
the placed code that serves it, as it loads
([halo](../halo/README.md)). **A program with node code says what that does on a computer in
`Program::ON_A_COMPUTER`**, in the same part: a title and one sentence, for the person whose computer it
is and for anybody who looks at what that computer runs, so it never says `your`. Its `works_for` says who has it
work there: accounts its owner lets in, each by its slot's terms, which gives it a switch on the page of every
computer in Computers; the network alone, whose work names no account; or nobody by a call, for one that reads no
terms. The last two have no switch there: an owner puts them on a computer from their own page in Software, and
they go by the name the catalog gives them. Computers shows a program that says nothing by its id
alone, and founding's `catalog` test fails on a founded one. The part
`<program>.tool-files`, the `ducktape.tool-files` section, is
the agent tools it brings ([Tool files](../../app/harness/README.md#tool-files)).

harness's `network_schema` reads both sections of the code a program runs.
With no program it lists every program that runs with its `about`; with a
program, its index (each op and query by name with its description); with an
`op` or a `query` too, that variant's description, its example (the
section's, else one `borsh_json::variant_example` makes), its shape, the shape
of what it returns and each type those name; with `whole`, every shape at once.

**The append-only rule.** Borsh encodes a variant by its tag, which is its
position unless the enum names it, and a host describes an op that landed
at any height with the program's *current* code. So `Op` only grows at its
end: append a variant, never insert or reorder one, and never give a tag a
second meaning. The test every scaffolded program starts with holds you to it:

```rust
#[test]
fn op_variants_only_append() {
    assert_eq!(describe::variants::<Op>(), ["Open", "Vote", "Close"]);
}
```

**A published op or query stays.** Other networks run these programs, and
their people and agents write its ops and queries by name: in tool files,
scripts, prompts and views of their own. None of that is in this repository, so
finding no caller here says nothing of whether one is there. So an op or a query
that a published release had keeps its name and its tag, and so does each kind
its fields take. One that is no longer wanted is deprecated (above). schema-diff
marks one that is gone `!`, its tag kept or not. Each stays in the interface of
every network founded later, so publish one only once it is what you mean to
keep.

**What no release had goes, its tag kept.** So does a variant of `Reply` that
nothing answers any more. The enum takes its tags from Rust's discriminants
(`#[borsh(use_discriminant = true)]` with `#[repr(u8)]`), and the first variant
after the gap names its own, so every later one keeps its tag:

```rust
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    Open { title: String },
    Vote { poll: u64, choice: u8 } = 2,
    Close { poll: u64 },
}
```

Tag 1 (a `Rename` that is gone) is then in no schema, `network_schema`, tools
section or `describe`; bytes that carry it no longer decode and are refused
as invalid input; what that op returned leaves `returns` with it. The variants list shows the gap as `"-"`
(`["Open", "-", "Vote", "Close"]`). A tag never means two things: a new
variant goes past the highest. The last variant goes only with a test that
nothing takes its tag, since the next schema no longer shows it as taken
(valset's `the_tags_that_ended_a_network_for_its_people_stay_taken`). A variant
a stored row may hold stays, or that row stops decoding. Moving tags is what
breaks clients: deleting `programs`'
`Query::Grants` (#478) without keeping its tag moved `Roster` from tag 7
to 6, and every app built before the move could not list views on a
network that ran it.

The test above lives in the crate it guards, so the change that edits the
enum can edit the list too. What a change can't edit is the check its Set
needs, the tools repo's `schema-check.py`. It reads the interface out of the
new code and out of the code that runs, and refuses any difference
`schema-diff` marks `!` (a field added, removed or retyped, a variant
renamed, retyped or dropped from the end, or a tag taken again, in `Op`,
`Query` or `Reply`, and any variant gone from `Op` or `Query`) that no ruling
there covers. Such a ruling lets an op or a query go only where it says that no
published release had it. A variant gone from `Reply` with its tag kept is
marked `-` and passes. founding's
`the_committed_interfaces_are_the_built_ones` holds the files to the
crates: a change that grows an interface writes them again with
`INTERFACES_WRITE=1 cargo test -p founding --test schema`. That refuses every
difference marked `!`, so whoever makes one reads it before the merge and not
at the Set. One that a ruling is to cover, or of a shape no network runs, is
written with `INTERFACES_WRITE=breaking`, which writes over all of them and
names each, so read what `1` refuses first. It also refuses a table or a walk
that is gone with nothing said of its rows
([moves](../../sdk/moves/README.md)). Each file is its
interface's Borsh schema as JSON text, one item a line, so forge and git
merge two changes that grow different parts of one interface. Two appends
at one enum's end still conflict, since both take the same tag. The one that
lands second moves above every tag main has by then, and never into a gap the
first left for it: a network that runs the higher tag already takes a lower one
for a tag used twice, and holds the new code back.

A program's tables are part of its interface too. `impl Program` names each
table it keeps (`const TABLES: &'static [Table] = &[THREADS.table(), …]`, from
store's `Map::table` and `Item::table`), and its schema carries them under
`tables`. A row the old code wrote must still read, so under `tables` a
variant gone from a row's type is marked `!` even with its tag kept, and no
ruling waives it: keep reading the old variant (deprecate it, above), or
remove the rows that hold it before the code that drops it ships. A table read
through store's `Shrunk` (its row type dropped fields from its end) is declared as
`ReadsALongerRow<T>`, and a field gone from that end is marked `-`: the old row
reads, its tail unread. A row kept under a key written by hand (`ctx.put`) is
declared with `program::schema::table_at::<Row>(PREFIX)`.

Every program says which tables it keeps, `&[]` for none: writing the
interface of one that says nothing fails, and so does packing it. A program
seated in a `MockChain` that writes a key outside its declared tables fails
that test, naming the key, so a table left out is found by the program's own
tests rather than by the first change to its rows.
The rows a library keeps in the program linking it are the program's too: the
library exports their list and the program joins it to its own,
`joined::<{ OWN.len() + mls_groups::TABLES.len() }>(&[OWN, mls_groups::TABLES])`.

**Each query names its reply.** `#[derive(program::Ask)]` with
`#[ask(Contract)]` (the program's contract) and, on each variant, the reply that answers
it writes one type per query into `poll_contract::ask`, built like the variant. A
view asks one alone and gets that reply, typed:
`cx.host().query(poll_contract::ask::Tally { poll_id })` is a `Vec<u64>`, with the
same bytes on the wire as `Query::Tally`, and no arm for the replies that
answer other questions. A reply with named fields is answered as their
tuple (`#[ask(Reply::Thread { root: Option<Row>, replies: PageResponse<Row> })]`).
The program takes the same answers up with `const ANSWERS: Option<Answers<Query, Reply>> =
Some(Query::ANSWERS);`, and the SDK refuses any other reply of its handlers. What else
`#[ask]` can say is in [the SDK's README](../../sdk/program/README.md).

A field added to an existing variant changes its bytes too; that is a new
variant. `Query` and `Reply` follow the same rule: the app, other
programs and views built at other commits read them by tag, and the
`interfaces` gate holds all three.

**What an answer holds grows inside an `Open`.** An app already installed, a node
or a linked network reads your answers with the contract it was built with, and
no Set updates it. Borsh reads the whole of a value or none of it, so one row
with a field or a kind such a reader has no name for costs it the page. What may
grow stands in an `abi::open::Open`: a field is added last, as a `Later`; a list
whose rows may gain kinds is a `Vec<Open<Kind>>`; and an enum of names alone is
written with `abi::words!`. Core's `docs/growing-shapes.md` gives each form and
what a reader built earlier sees. `schema-diff` marks `!` a field or a kind added
to what an answer holds outside one. A kind added there (`Change::Outgrown`) is refused as a change to a
contract, and holds no network's update: a network founded before it can only take the code as it is.

An answer that was live before it had one keeps its bytes, and the growing answer
is a new query beside it. The two may share a type only until that type grows: a
kind added to it would reach the kept answer's readers too, and `schema-diff`
refuses it there. From then on the kept answer has a type of its own, with the
kinds it always told at the tags they always had, and leaves a row of a later kind
out: valset's `Ballot`, beside `Motion`.

Every list a client asks for takes a `store::PageRequest` and answers a
`store::PageResponse` (section 3); the row types (`PollRow`) live beside
the enums so a view renders what the program keeps.

## 3. State: tables over `store`

**State holds only what programs need to decide.** Every key a program
writes is consensus state: every node stores it, every proof covers it, and
every node that joins the network downloads it. So a program keeps only what
an op, or another program's ask, reads to decide something. A record of what
happened (who signed which frame, a conversation's transcript, a stream once
it's folded) is an index: whoever wants it rebuilds it from the blocks, and
the blocks are the record. Before adding a table, name the decision that
reads it. And don't rewrite a growing value whole at every step: each
rewrite stays in the log until its floor passes, so a value that grows by a
piece per event costs every node the square of its size. Append the pieces
as rows of their own and fold them when they're read.

A program's state is its own key space of bytes; no other program reads
its keys (section 6 is how you ask). `store` puts typed tables over
it, declared once as `const`s in `rules.rs`:

```rust
use store::{Map, Set};

pub(crate) const POLLS: Map<String, PollRow> = Map::new("poll/");
/// Votes per option: `(poll, option)`.
pub(crate) const TALLY: Map<(String, u32), u64> = Map::new("tally/");
/// Who voted, so each account votes once.
pub(crate) const VOTERS: Set<(String, AccountNumber)> = Set::new("voter/");
```

- **Prefixes.** Every key of a table starts with its prefix, and two
  prefixes must not be prefixes of each other (`"m/"` beside `"m/x/"` would
  read each other's rows). One word and a slash is the convention.
- **`live/` and `live-nodes/` are reserved.** They hold the rows the node
  reads (`program::live`, `abi::live`): who may publish and subscribe to the
  live tracks of the program's rooms, and through which nodes. No table may
  use them, and `TABLES` never names them.
- **Keys** encode through `store::KeyCodec` so byte order is value order:
  integers big-endian, strings and byte vectors NUL-terminated (a shorter
  name sorts before its extensions), `Principal` as its borsh, tuples
  concatenated. A tuple key scans by its leading elements: `TALLY.prefix_of(&poll_id)`
  is every `(poll_id, _)` row, which is how every "in this poll" read works.
  A key part that should list newest first is stored as `u64::MAX - n`
  (chat's `newest_first`).
- **Values** are borsh. A row that does not decode is refused `corrupt`,
  never a panic.
- **Reads take `&QueryCtx`**, which an `&ExecCtx` derefs to, so a rule that
  only reads is written once and serves both. Writes take `&ExecCtx`.

The methods: `get`, `has`, `put`, `remove`; `scan(ctx, range)` over a
`Range` the table builds (`prefix_of`, `below`); `all` (unbounded: for a
program's own rules, never a client's query); `range`/`range_of` for a page.
`Item<T>` is one value at one key (`COUNT.update(ctx, |n| *n += 1)`).

**Pages.** A client's listing answers a bounded, resumable page:

```rust
pub(crate) fn polls(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<PollRow>, Error> {
    Ok(POLLS.range(ctx, page)?.map(|(_, row)| row))
}
```

`PageRequest { after, limit }` is what a client sends (`PageRequest::first(n)`,
then `PageRequest::resume(reply.next, n)`); no limit asks the first
`store::LISTED` (20) rows, `PageRequest::every()` asks every row by name, and a
bound the network configures applies with `page.bounded(max)`. `PageResponse { height, items, next }` answers with the
height that answered (the ctx's: no program passes it) and an opaque cursor
for the page after. A cursor is
bound to the listing it came from (a cursor from one listing handed to
another is refused `stale`) and cannot escape its prefix.

Reads see the frame's own writes so far. `committed_get`/`committed_scan`
read as of the last committed block, which a program rarely wants.

## 4. Rules, errors and codes

A rule checks, then writes. A refused op's writes are undone by the host,
so nothing needs rolling back; but writing only after every check keeps a
rule readable and the native `attempt` check (section 8) trivially true.

```rust
pub(crate) fn vote(ctx: &ExecCtx, voter: AccountNumber, id: &str, option: u32) -> Result<(), Error> {
    let row = poll(ctx, id)?;
    if row.closed {
        return Err(wrong_state(format!("poll {id} is closed")));
    }
    if option as usize >= row.options.len() {
        return Err(invalid(format!("poll {id} has options 0..{}", row.options.len())));
    }
    ctx.require_user_or_program_account(voter)?;
    let voted = (id.to_owned(), voter);
    if VOTERS.has(ctx, &voted) {
        return Err(already_exists(format!("account {voter} voted in {id}")));
    }
    let key = (id.to_owned(), option);
    let count = TALLY.get(ctx, &key)?.unwrap_or(0);
    TALLY.put(ctx, &key, &(count + 1));
    VOTERS.insert(ctx, &voted);
    Ok(())
}
```

An `Error { code, message }` is a code token and one sentence for a person.
The code says what a caller does about it; the constructors in `program` are
named by it:

| Constructor | Code | The caller |
|---|---|---|
| `invalid(..)` | `invalid_input` | fixes the request; retrying it unchanged never succeeds |
| `not_found(..)` | `not_found` | names a thing that exists |
| `already_exists(..)` | `already_exists` | creates under another id, or treats the create as done |
| `wrong_state(..)` | `wrong_state` | changes the thing's state first (a closed poll takes no vote) |
| `unauthorized(..)` | `unauthorized` | acts as someone else |
| `capacity(..)` | `capacity` | sends less or removes something |
| `stale(..)` | `stale` | re-reads and retries (a cursor from another listing, words written over what someone changed since: [docs/development.md](../../../docs/development.md), "When two change one thing at once") |
| `corrupt(table, key, what)` | `corrupt` | an operator: stored state failed an invariant |
| `unexpected_reply(program, asked, &reply)` | `unexpected_reply` | an operator: a sibling answered another shape |

`program::code` has the full list; `unknown_program`, `trap`, `protocol` and
`sequence` are the host's, which a program meets only as a sibling's
answer. Word the
sentence for the person or agent who reads it in a refusal and knows nothing
else of your program: what was asked, why not and what to do next, no
internals. Where only someone else may send the op, end it with whom to ask
and through which program of this network, and write nothing after that: only
the ask a refusal ends with is made into a request. For an account that is
`ctx.ask_account_to_sign(7, "this op")?` (`identity_role::AsksAccount`),
which says instead that nobody signs for an account of a program's own, a
resource's or another network's; for an owner kept as an ownership `Party`,
`ownership_role::asked_to_sign(ctx, &party, "this op")?`; and for
the validators' vote `env.ask_to_vote(role)`, with which `env.authority()?`
ends its own refusal. For anyone else it is `env.ask_to_sign(who, "this op")`.

Bytes that do not decode as your `Op` or `Query` are refused `invalid_input`
before `execute` runs ("poll: Op did not decode: …"); `init`'s params go
through the same `program::decoded` if you take any.

## 5. Sender, origin, identity

Every context carries the call's `Env`: `chain_id`, `height`, `time`,
`program` (this program's own id), `origin`, `sender`, `roles`, `cause`.

The host resolves **who a frame acts as** once per frame through the
identity role and hands it over as `sender`: a signed frame acts as the
account its key holds, a message as the emitting program's account, genesis
and the kernel as the chain (`Root`). A key that holds no account still
runs, as no one. A write reads it first thing:

```rust
fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    // every op acts as an account: a user, a program account or a system account
    let account = ctx.sender_account()?;
    match op {
        Op::Open { poll_id, channel, question, options } => open(ctx, account, poll_id, channel, question, options),
        Op::Vote { poll_id, option } => vote(ctx, account, &poll_id, option),
        Op::Close { poll_id } => close(ctx, account, &poll_id),
    }
}
```

**The first line of `execute` keeps strangers out.** Whoever reaches one of a network's nodes can
sign a frame, on a closed network too, and an op that never reads its sender runs for them: it
spends what the network's owners pay for, or leaves rows nobody answers for. So where not every op
needs the account, `execute` opens with `ctx.signed_by_an_account()?`, which refuses a frame signed
with a key that holds none and passes what a program or the chain sends. Put it before the `match`,
never inside an op, so an op you add later is behind it as well.

- A program whose placed code sends its ops with the node's own key opens with
  `halo_role::signed_by_an_account_or_node(ctx)?`: a node someone claimed before a claim gave its
  key an account may hold none yet, and passes too.
- An op that such a key sends by its nature is let past the line by name: it joins, lists its
  computer or votes as a member's node. Something else must then bound what it leaves, as identity's
  places for `AskToJoin` do.
- "Any account" in a description or a README's table of who may call each op is an op this line alone
  guards.

founding's `tests/no_account` sends every op of every program here with such a key. It fails for one
let past the line that its list does not name with why, and for one that leaves a row there without
being named as leaving rows its program bounds.

`ctx.sender()` is the `Principal` (`Account(n)` or `Root`) and refuses a
frame that acts as no one; `ctx.sender_account()` is the number and refuses
the chain. A user of a linked network is an account too, one identity issued
them (`Kind::Foreign`). No row a program writes ever names a bare key.

The **origin** is the raw caller (`Origin::Signed(key)`, `Program(id)`,
`Root`), for the few rules that need it rather than the account:
`env.signer()` (blobs takes a receipt from a validator's key),
`env.sending_program()`, `env.sent_by("forge")`. Chat's `poll:<name>` ids
belong to the program the prefix names, checked on the origin.

The **identity role** answers who an account is. `ctx.require_account(n)`
asks it (`Who`) and refuses an account that does not exist: chat's dm
counterpart, forge's reviewers. Ask a role at the program that fills it,
`ctx.env().role(abi::role::IDENTITY)?`, never by a name you assume. What it
answers of an account (`identity_role::Known`) is what a view shows beside a
name.

The **programs role** says which id a program runs under. A program may be
renamed, so an id an op names may be a former one: `ctx.runs_as(&id)` asks
the role for that one program (`Program(id)`) and answers the id it runs
under now, or `id` itself where nothing runs by it; `ctx.row_of(&id)` answers its
whole row, code and params, or none. `ctx.party_runs_as`,
`ctx.ownership_runs_as`, `ctx.same_program` and `ctx.sent_by_program` are
the same question over a party, a list, two ids and the sender. A program
that keeps ids holds a `store::Renamed` and calls its `follow` from
`Program::renamed`, so a rename costs it two rows and rewrites none
([roles.md](../../../docs/roles.md), "Renaming a program"). A native test's `MockHost`
answers `Program` from the renames given to `host.renamed(from, to)`.

What one id lists costs one read whatever the network runs: `Program(id)`
follows a rename and answers with the params, and `Names { names, at_height }`
answers every name an app ever ran by, what it lists at a height, its
program and its view, who may change it, and the changes that wait for it. `Roster`
answers everything that runs at once, params included: it is for a founding's
whole copy and for the page that lists every app.

Who may write something an account owns is the ownership role's to decide
([roles.md](../../../docs/roles.md), "Who may write a key"), from the owned rows the op
rewrites. A rule no owned row carries, the program checks itself in the op, never in `access`
alone: a founding fills no access role, and with none nobody asks it. On a network whose
validators' vote binds the access role, the access program judges each op as well, and a
program answers it two questions. `Program::access(ctx, op)` names what an op needs: a
`Need::write(key)` or a `Need::delete(key)` for each key the op changes,
where a key is a `/`-separated string the program chooses (files uses the
path, chat `chat::message_key(channel, seq)`). `Program::resource(ctx, key)`
answers who owns a key and which list holds when no one has set one,
`Resource { owner, default }`, from what the program already stores. Before
the op runs, the kernel asks `access`; with any need, the access program
checks each against the actor (`env.actor()`: the sender's account and, for
a message, the program that sent it), and its refusal refuses the op. A
program with nothing to gate answers `Ok(Vec::new())` and
`Ok(Resource::default())`, as `crates/sdk/program/examples/counter.rs`
does.

A list is a `program::Ownership`: `Owner` (the owner alone),
`Listed(parties)` (the owner and the parties listed, each a
`Party::Account(number)` or a `Party::Program(id)`) or `Anyone`.
`allows(owner, actor)` decides; `settled(owner)` keeps each party once and
never the owner, an empty list being `Owner`. The lists live in the access
program, never in the program whose keys they cover: a key's owner, or the
program itself, sets one with `access_role::Op::SetList`, and a program never
copies an owner into it. A list holds account numbers and program ids, never
names, so renaming an account changes nothing it allows. While the
ownership role is bound beside access, a write to a key a program claims as
owned needs both: the access list and the key's ownership policy, which with
no default of its owner's is their "Only me". So a list set with
`access_role::Op::SetList` alone opens no claimed key; its owner also says who writes it
beside them (`ownership_role::Op::LetWrite`), as `files_set_list` does. One party let in
or taken off a standing list is sent as that alone, `Letting::Amended` in either op, as
forge-view's Grant and Revoke do: a list sent whole would undo what
someone else changed since it was read. A program that reads a list
for a rule of its own asks the access program. The access role
is optional ([roles.md](../../../docs/roles.md)): `program::access_checker(roles)` names
the program that fills it, or none, and with none the kernel checks
nothing, so anything sent to the access program is sent only while it names
one, and a view asks programs' `Roles` and the same function. Whom an agent
answers is no access list: it is identity's (`Change::Answers`,
`Refuses`; [roles.md](../../../docs/roles.md)).

`Env::authority()` admits only a message from the program bound to the
validators role, which sends one when its validators' vote passes a
`Motion::Role` for the programs role; the programs role admits it, or any
account's frame on a program that fills no role ([roles.md](../../../docs/roles.md),
"Updating a program"), before scheduling or cancelling a change.

A program the programs role lists as a hook ([roles.md](../../../docs/roles.md), "Hooks") is
told of every frame a block carries through `Program::hook(ctx, record)`, or,
once per block with every record, through `Program::hooks(ctx, records)`,
which runs `hook` for each record in turn unless the program overrides it:
every program `export!` builds exports the marker that asks for the batch
(roles.md, "Hooks"). `program::hook` and `program::hooks` call it only when `Env::kernel()` admits the origin (the
chain, `Root`); a program that does not override `hook` refuses the call.
`activity` is the one this repo founds.

Every key a program writes is **shared** (general data: no owner, no policy,
only the program's own code governs it) unless the write that creates it
**claims** it: `ctx.set_with(key, value, Some(kind))` sends the kernel's
`SetOwned`, and the account the frame acts as becomes the key's owner, an
item of that kind. From then on the kernel hands every run that writes the
key to the ownership role, which refuses another account's change where the
owner's policy says so ([roles.md](../../../docs/roles.md), the ownership row). A claim on
a key that already holds a value is a plain write. A table of owned items is
a `Map<K, Owned<T>>`, whose every `put` claims its row:

```rust
const VOTES: Map<(String, AccountNumber), u8> = Map::new("vote/");
const POLLS: Map<String, Owned<PollRow>> = Map::new("poll/");

impl Kind for PollRow {
    const KIND: &'static str = "poll.poll";
}
```

`Map<K, Owned<T>>` reads and writes `T` itself, the same bytes as
`Map<K, T>`, and claims each row it creates as `T::KIND`, which a user's
defaults and policies know it by (`kind()` says it). A row type another crate
defines names its kind through a marker type of the program's own
(`Map<String, Owned<ServiceRow, Service>>`, `impl Kind for Service`). Every
other table, and a raw `ctx.set`, is shared, and a program that never claims
pays nothing for the guard. When others' ops write an item's record (a change's reviews, close
and merge), the owned row is a small row of its own beside the shared record
(forge's `Authorship`), which the item's own ops write.

The program states each owned table in its code. What a person calls many of those items is a sentence in the
program's `pack/`, under `no_network_may_word` since it says what a policy governs. Give it no values, tabs or line
breaks. With the pack built as for any program (`sentences::build` and `sentence::sentences!()`), `sentence::in_each!`
pairs the sentence with each language's tag at compile time, English first:

```rust
const OWNS: &'static [Owns] = &[POLLS.owned(sentence::in_each!(crate::sentences::polls))];
```

`export!` writes them into the wasm as the section `ducktape.owns`, a line per table: its kind, what its keys
begin with, then each tag and its words, a tab between. `Query::Carries` answers it for every running program, so
Settings offers a default for each kind this network's programs keep and a policy's page says what it governs, with
no list of either anywhere. A program that claims a row of a kind its `OWNS` leaves out fails its own test
(`program::owns`). What one item is called, and the link that opens it, its program says by the trait `resource`: a
`Describe` of `What::Item` with the row's key, refused as `unauthorized` to a reader who may not see it. A program that
answers no `resource` has its items called by what their keys read as.

Four rules hold for every owned table:

- **The guard sees only the keys a run writes.** An op that acts on an owned
  item must write that item's row, even when nothing in it changes (bump a
  `rev` on it), or no policy governs the op.
- **What other accounts write leaves the owned row.** A count, a tally or a
  timestamp that another account's op updates (a reply count, reactions, a
  repository's last activity) lives in a shared table keyed by the item, or
  the owner's narrowed policy refuses those ops.
- **A changed stored type is a new table.** Rows already stored keep
  decoding under the old one until a migration moves them.
- **Never delete an owned row to mean "empty".** A key's owner is whoever
  created it, so a row deleted and written again belongs to its new writer.
  Keep an empty value, or fold the row into the item's own.

A program whose items nest need not claim each one. files keeps a
`guarded/<path>` row only where a path's owner guards it (`Guard`), and each
write rewrites the nearest one at or above the path it touches, so that row's
policy decides the write and everything beneath it; with no row above, anyone
writes. A file or link put over a folder replaces it, so it answers to every
guard beneath it as a Remove does, and those guards go with it. A file created
beneath a chat message has a row of its own, so it is its uploader's as their
message is: claimed, or, where the file's meta names the program that takes it
out with its message, recorded with `Record` (below).

A claim links the new row to its creator's default policy. **A row whose writers
that default does not say is written unclaimed**, and in the same run the program
sends the ownership role `Record` with the row's key, its owner, its kind and the
rule: `Rule::List` says whom a list lets write, whose policy it is and, in `at`, the
program's own key for it, and every row recorded with that key shares the one
policy. Nobody is shown the key: people read `Rule set by an app` until the owner
names the policy, and a program whose rule needs a name in their words sends
`LetWrite` with one. The guard judges the run before what it sent is delivered,
and leaves a key with no record alone, so the record is there by the end of the
transaction, and a refused `Record` takes the row back with it. Use it only for
what the op's own sender asked: files records a file so for the program its
uploader's put names.

A program that moves an owned row to another
key (a renamed path) writes the new key unclaimed, sends the ownership role
`Moved { from_key, to_key }` in its own message, as its own account, which
moves the record with its owner and policy, and then deletes the old key
(files' own `Vacate`), which no record guards any more. The records move only
once the run ends, so files refuses a move that carries guards beside any other
change in the same commit. A program that hands owned rows to another program
moves their records the same way across programs: the giver sends `Offer { to }`
in its own message, as its own account, the taker writes each row unclaimed and
sends `Take { from, keys }` likewise as itself, which moves each record onto its
own key with its owner and policy, and the giver then deletes its keys, which no
record guards any more (chat's history, through conversations' `Move`).

Rows a program kept before the ownership role was seated have no record, and
the guard leaves a key with no record alone. A network founded now seats that
role with its programs, so it has none, and a program adopts only what it
writes unclaimed itself (above).

## 6. Talking to other programs

**A query is a read.** `ctx.query::<Q, R>(program, &q)` runs the sibling's
`query` in this frame, borsh both ways, and moves no state. poll asks chat
whether the channel exists before it opens:

```rust
fn room(ctx: &QueryCtx, id: &str) -> Result<Option<chat_contract::ChannelInfo>, Error> {
    let asked = chat_contract::Query::Channel { channel_id: id.to_owned() };
    match ctx.query::<chat_contract::Query, chat_contract::Reply>(chat_contract::PROGRAM, &asked)? {
        chat_contract::Reply::Channel(room) => Ok(room),
        other => Err(program::unexpected_reply(chat_contract::PROGRAM, "Channel", &other)),
    }
}
```

Link the sibling's contract (`chat-contract = { path = "../chat/contract" }`) for its types, and
the sibling itself under `[dev-dependencies]` where a test seats it. The sibling's refusal is your `Err`.
In a repository of your own the line has the SDK's `git` and `rev` in place of `path`. A contract is called after its
program, `<name>-contract`. One that cargo no longer finds at a newer commit had another name until January 2027:
`halo-extension-<name>-contract`, or `notifications-contract` for what is now `attribution-contract`.

A halo's placed code asks another way. There `ctx.query` is the halo's proven-row read: its
request is a `Scan` of the named program's rows, as `store`'s `rows_of` asks it. A program's answer
is asked with the `QUERY` host call, `ctx.call_raw(QUERY, QueryAsk { program, query })`, and
awaited; a program's `Query` sent through `ctx.query` there does not decode as a `Scan`, and the
run is refused.

Placed code sends an op with the `LAND` host call, which answers what the op returned once a block
applied it. That is not yet the end of an op whose program waits past its block, as for a server it asks
through egress: such an op goes on alone, and where it fails then, `LAND` has answered long ago and
nothing tells the placed code. So where placed code lets go of something once its op is done, the program
keeps in a row how that op stands, the placed code follows the row, and the program's `upgraded` writes
there that what still waited was cut off, since new code ends it with no word (push's `handed`).

A halo's host serves a placed run five host ops: `Query` (that row read), `BlobGet`
(`ctx.blob_get`), `Crypto`, `Output` and `Await`, which every host call goes through. It refuses the
rest: `ctx.blob_stat`, `ctx.blob_read`, `ctx.client`, `ctx.root` and reads and writes of the program's
own state. The SDK panics where a refused read has no `Err` to answer with, so the run ends there, and
so does every later run that reaches the same call. `ctx.blob_get` is refused as well while the node
still fetches a blob the chain names. Ask blobs whether a blob is held (`Held`, through `QUERY`; it
answers for what a bundle names, not for what a program's line alone keeps) before reading one that
may not be here. The tests of placed code run over `MockHost::placed()`,
which refuses what a halo's host refuses; `MockHost::default()` answers as the chain's does.

Placed code says whether it is handed heads: `Placed::HEADS`, which `export_halo!` writes into the
wasm's `ducktape.halo.heads` section and the halo reads once, as it loads the code. `Heads::None` is
the choice for work the chain's rows announce: follow those rows (the `FOLLOW` host call, asked at
`Placed` and again at `Unfinished`) and act on `Seeded`, `Changed` and `Unanswered`, so a quiet
network starts no run. Work a run left open is handed again to either kind (below).
`Heads::Each` costs a run and a pin at the node every block on every node the program is placed on,
and is for work no row of this network announces. None of ours needs it: where crosspond waits for
another network, it moves a row of its own once an epoch. A time the chain knows needs none: the
program books it with the scheduler and writes the row its placed code follows, as model does for
each grant's renewal. Nor does what another program answers: follow the rows it answers from, as
files follows identity's.

A halo hands a placement that takes them a run for every new head without waiting for the last one
to end; only a run that takes the `HOLD` host call makes the next head wait. Work that must not overlap
itself, such as one conversation with a linked network's relay, takes the `LOCK` host call with a
name for that work (`relay/<link>`), and a run that finds it `Busy` leaves the work to a later
head. `None` code has no later head, so it may leave `Busy` work only where the run holding the lock
does that same work, as forge-sync's run holding a pack's lock builds that pack. A lock
is this placement's alone and is given back at the latest when its run ends.
The serving end keeps the same rule for a peer whose code it does not control: crosspond waits on a
linked network's stream only under `served/<link>`, and one that finds it `Busy` is waited for no
more, so a peer that dials on every head holds one run here, not one per head. What a stream's
opening carries has arrived with it and takes no lock.

A placed run's `Err` says the work it was handed is still to be done. The halo hands that work
again at each head until a run over it ends well: blocks as `Unfinished`, a follow's writes as
`Unanswered`, with the last run's reason. A follow is its program and prefixes: `Unanswered` names it
by the `id` your code asks it by now, so a new version may number its follows anew. Writes of a
follow it no longer asks wait until it does, and a follow it asks for the first time is seeded with
every row. Return `Err` for work a later run may finish. For work
that can never be done, tell the chain so and return `Ok`; an `Err` there comes back at every head.
A run whose `SUBMIT` frame no block came to hold has its work handed again too, though it returned
`Ok`. A frame its program refused has not: a run that must know what the chain answered awaits
`LAND`. A follow the node refuses arrives once as `Cut` and the halo opens it again, so a run handed
`Cut` has nothing to do where the refusal passes by itself.

A follow past the node's bounds is refused at every head, and your code goes on without those rows,
with the computer's log alone to say so. A computer holds at most 200 follows and proofs at once for all the
programs placed on it, one follow names at most `MAX_PAGE` prefixes, and one your code asks no more
keeps its place until new code is placed. So neither may grow with your rows, as one follow for each
order or each linked network does. Follow a table by its prefix and act on the keys each event hands.
Where one row's work must not hold up another's, spread the rows by their number over a fixed count
of follows, as crosspond does with its links (`crates/system/crosspond/halo/src/follows.rs`).

Work the chain handed to a node that then stops running the program is told
to the program by halo, through the `placed` trait ([halo's README](../halo/README.md)).

**An emit is a write** the target runs in this frame, as a message from
this program, once your handler returns Ok; messages run in emit order,
each before the next, depth first, at most 11 deep (the kernel's `MAX_DEPTH`; a network founded when it was 8 nests 8 deep until its nodes announce the height it switches at). `ctx.emit(target, &op,
reply)` names the target's `Op` and answers a `MessageId` (this program and
the message's number, which no other message on the network shares). What
the target's refusal does is `reply`:

- `Reply::None`: the refusal fails this whole frame. Every host is left as
  it was, your writes included. poll's closing line must land, so the
  close is posted this way: a channel that refuses it un-closes the poll.
- `Reply::Wanted`: the target's writes are undone, and its outcome comes
  back to you as `Program::reply(ctx, id, outcome)`, a run of its own whose
  `cause` is `Cause::Reply`: in the same frame, or, when the target is an
  awaiting program that parked, in the submission that finishes it. Return Ok to absorb the
  refusal, Err to fail the frame after all. The default `reply` absorbs an
  applied outcome and returns a refusal, so a program that never wants a
  reply leaves it alone. The reply, and all it emits, runs before the next
  message your handler emitted, so a message that must come before what the
  reply sends is emitted before this one: two reports of one object reach
  attribution in rising revision only so.

Either way the message spends this frame's fuel. A refusal can be absorbed; a target that spends all
there is leaves none for your `reply`, and the frame is refused with it. What must not decide whether
your op stands, such as telling others what it did, goes in a run and with fuel of its own in the next
block: `scheduler_role::run_apart(ctx, target, payload)`.

`ctx.emit_as(account, target, &op, reply)` (and `emit_raw_as`) sends the
same message as `account` instead of this program's own account. The host
asks the identity role `Runs { program, account }` and runs the message as
`account` only when identity answers with it: an active program account
whose script calls this program (identity's `SetScript`), or the active account of a
resource this program keeps, which it gets by asking (identity's `ResourceAccount`). Any
other answer refuses the message, which `reply` then handles like any refusal. A call acts as an
account the same way (`ctx.call_as`, `call_raw_as`, below), and the refusal
is the call's answer. A call or message acting as an account still comes
from this program: its target sees this program as its origin, so a watcher,
scheduled entry or namespace it grants is this program's.
`ctx.carry_raw_as(account, target, payload)` carries an op of `account`
instead: the same `Runs` check, and the target sees `account` as its sender
and no program as its origin, as if the account had sent the op itself.
harness carries the ops of the agents it runs, so every program judges the
agent's account alone, never harness's.

A user of a linked network acts here as the account identity issued them
for the link and their account there (`identity_role::Op::Crossed`,
`Kind::Foreign { link, account }`). crosspond has identity issue it, or name
it again, for each packet it takes, and runs the packet's op as it with
`ctx.emit_raw_as`; identity's `Runs` admits a foreign account only for the
program bound to the crosspond role. A test runs a frame as such a user with
`MockChain::submit_acting(crosspond, account, target, &op)`.

A program takes ops from users of a linked network by filling a role that a
crosspond port names: the validators' vote `Port { role, from }` lists the
networks whose packets run on the program bound to `role`, and chat fills the
`chat` role for this. A packet's op is the target's own `Op`, encoded, and
its result or refusal goes back to the sending network as the packet's ack.
A program sends a packet for one of its accounts with crosspond's
`SendFor { to, port, op, deadline, account, told }`, which only the program
bound to `port` here may send (`crates/system/crosspond/README.md`). `told`
is the start of an op of that program, which crosspond sends it with the
packet's `Delivery` appended once the ack lands, as attribution appends a
change to a `deliver` prefix below. A network crosspond holds no link to
links itself here with `Join`, on its own proof, while the vote's `Door`
is set; the door names the roles it is ported to.

The same script routes `attribution`. A program sends attribution
`Register { deliver }` once (harness does in its `init`, which founding runs
like any frame, so what `init` emits is delivered); `deliver` is the prefix
attribution puts before each change it hands that program, the encoding of
the program's own op variant. A change about an active program account whose
script calls a registered program goes to that program alone, as
`deliver ++ borsh(change)`; a change about a user, a suspended account, or an
account whose script calls a program that never registered is recorded and
handed to no one. Whoever acts for such an account off the network follows
attribution's `notice/<recipient>/<seq>` rows (each key is the recipient and the
seq, both u64 big-endian) and reads each with `Query::Notice { seq }`.
A renamed program's objects, the index of their changes and its
registration are read, and reported on, under its new id where they stand.

A reply names only the message's id. A program that wants to know *what* it
was waiting for keeps that itself:

```rust
/// The poll each announcement was posted for, by the message's number; the
/// reply removes it.
const ANNOUNCED: Map<u64, String> = Map::new("announced/");

// in open(): the room may refuse the line (members only); the poll opens anyway
let posted = post(ctx, &channel, &format!("{id}:open"), &line, Reply::Wanted);
ANNOUNCED.put(ctx, &posted.seq, &id);

/// What chat did with an announcement: the poll records whether its line
/// landed; a refusal is absorbed, not raised, so the open stands.
pub(crate) fn announced(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
    let Some(poll_id) = ANNOUNCED.get(ctx, &id.seq)? else {
        return Err(wrong_state(format!("no announcement is message {}", id.seq)));
    };
    ANNOUNCED.remove(ctx, &id.seq);
    if let Outcome::Applied { .. } = outcome {
        let mut row = poll(ctx, &poll_id)?;
        row.announced = true;
        POLLS.put(ctx, &poll_id, &row);
    }
    Ok(())
}
```

and `program.rs` points `reply` at it:

```rust
fn reply(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
    announced(ctx, id, outcome)
}
```

The message acts as *your* account (identity's `OfProgram`), so the target
sees `sender: Account(poll's number)` and `origin: Program("poll")`. Chat
lets a program post under its own `<program>:<name>` ids
(`chat_contract::namespace::id(PROGRAM, name)`) and nowhere else.

`ctx.event(bytes)` adds to the call's receipt, for readers of the chain;
`ctx.set_return_data(bytes)` is the execute's output, which a `Reply::Wanted`
emitter gets back as `Outcome::Applied { output }`.

**A call waits for the answer.** A program whose execute is `async`
implements `Awaiting` beside `Program` (and leaves `Program::execute` out),
and exports with `program::export_awaiting!` (with `program::export!`, which would
refuse its every op, it does not compile). Its handler takes an owned
`Ctx`, which derefs to `ExecCtx`, and the op already decoded:

```rust
impl Awaiting for Feed {
    async fn execute(ctx: Ctx, Refresh { pair }: Refresh) -> Result<(), Error> {
        let price: u64 = ctx.call(ORACLE, &Ask { pair: pair.clone() }).await?;
        QUOTES.put(&ctx, &pair, &Quote { price, at: ctx.env().height });
        Ok(())
    }
}
```

`ctx.call(target, &op).await` (and `call_raw`) runs `target` with `op` and
`cause: Cause::Call { ticket }`, and answers its output, or its refusal as
`Err`. A target that answers in that run resumes you in the same
submission. A target that cannot answer yet calls `ctx.defer()`, keeps the
ticket, and later sends `ctx.resolve(ticket, answer)`; until then your frame
is parked, and it resumes in the submission that carries the resolve, with
`ctx.env()` reading that block. From protocol version `Settled` (core's
`abi::version::Version`) it resumes after everything that submission ran, on a
budget and depth of its own, and so does the reply of a parked frame to its
emitter. An answer that a booked run, an expired read or a code change gives
resumes it at the block's end, once all of those have run. Below that version
it resumes inside the resolve. Either way an op that resolves a ticket never
reads what the waiting frame does with the answer.

A call waits until its target answers; the awaits role puts no deadline on it,
and refuses it once the target no longer runs. An answer resolved before the
caller waits, in the run that deferred it or in what that run sent, fails the
caller's frame: return it instead.
Each run between two awaits is its own transaction: a refusal undoes only
the run it ends, never what an earlier block kept. `program::all(futures)`
awaits several calls together and answers their results in order; each
resumes your frame as its own answer comes. On a `MockChain`, seat
the awaits program (`chain.seat::<awaits::Awaits>("awaits")`) and the
awaiting program with `chain.seat_awaiting`.

On a network that runs with limits (valset's `Limits`), a block may have no
room left for the run an answer resumes. The answer is kept and your frame
resumes in a later block, the oldest answer first, with `ctx.env()` reading
that block.

The program bound to the egress role is asked by the trait `egress`:

```rust
use egress_trait::{Request, WEB};
let request = Request { service: WEB.to_owned(), head, body, delivery: Delivery::Whole };
let response = egress_trait::request(ctx, request).await?;
```

It answers the `http::Response` the elected node had, in a later block, or a
refusal when the node reports a failure or its node is no longer placed. It has no
deadline. `Delivery::Events { deliver }` (`pending_trait`) hears a `text/event-stream` reply
event by event instead ([roles.md](../../../docs/roles.md), the egress row). harness asks
a model's turn this way: `deliver` is `harness_contract::streamed_as(thread)`, the
encoding of its `Op::Streamed { thread, event }` up to the event, so each
event arrives as that op. It checks the sender is the program bound to the
egress role. Egress hands it each `seq` once and in order, and a `seq` back
at 0 means the node called the model again. The call's answer, an
empty-bodied `http::Response`, comes after the last event and says the
stream ended. A stream cut short is refused with the code `pending_trait::CUT`
and a request whose node let it go with `NODE_LOST`, while a failure the node
reports keeps `wrong_state`, so a caller tells them apart without parsing prose. A
service no node can answer is refused at once.
HTTP error statuses remain HTTP responses.

**Work that outlives its op ends once, and its caller hears it.** An op that starts work it does not
finish answers what it knows now, and says two things to awaits (`awaits_role::Ends`, on every
`ExecCtx`):

```rust
// in the op: the work goes on under a name of this program's own, at an address others can open
ctx.ending(Ending::later(&n, ducklink::path(&ctx.env().program, &[&n.to_string()])))

// wherever that work ends, whatever ended it: once, in one sentence any reader can show
ctx.end(&n, WorkEnd::failed(format!("delivery {n} came back: nobody was home")))
```

awaits brings the end to whoever asked for it, and drops it where nobody did, so the program never
asks who waits. Every way the work can stop needs its `end`: done, failed, taken back, replaced by a
newer one, its subject removed. Say `Ending::Now` on a path whose answer is the end after all. An op
that sets several pieces of work going, each of which others may wait for, keeps them in
`awaits_role::Several`. An op that hands its caller's wish on by a call of its own ends as that
call does (`ctx.ending_with`). To hear the end of a call it makes, a program holds it before it
awaits it: `ctx.hold(AwaitedCall { program, ticket }, CallBrought::to_op(|brought| Op::Came { brought }))`.
awaits' README has the whole of it.

**A read off the block path.** A query whose cost grows with what it reads
(a grep over a tree, a whole file) is asked of the kernel instead of run in
the frame:

```rust
let reply: Reply = ctx.query_outside("files", &query).await?;

// several: held unopened until the last is in
let asked = queries.iter().map(|query| ctx.unopened("files", abi::encode(query)));
for answered in all(asked).await {
    let reply: Reply = answered?.read()?;
}
```

A run is written down whole each time it waits, with all it holds, and read back for each answer. One
that opens an answer while it still waits for others has those bytes written and read again every time:
twelve answers of 8 MiB, opened as they came, held up a network's blocks for over a minute. Wait first,
and open last.

The call parks your frame. The member node the epoch assigns runs the query
off the block, as your program (`Origin::Program`), on its newest state (at
or after the block that asked), and puts the reply as a blob of kind `read`.
Once the blobs role holds it, the kernel holds it for your program on line
`read/` + the call's ticket (u64 big-endian, `program::kernel::read_line`) and resumes you with
`Read { entry, at }`: `entry` names the blob (`id`, its framed `len`,
`kind`) and `at` is the height the member read at. The resume costs the
same whatever the reply's size, and the frame reads the bytes only if it
asks for them (`Unopened::open`), which lets go of the hold, as dropping the answer does. A run that
ends refused or cut off lets go of nothing it held: that stays on every validator until your
program's new code takes over, when the SDK lets go of every read's line. So refuse whatever you can
before you ask, and judge it again once the answers are in, since the state moves while you wait. A
program that asks `reads::PROGRAM` itself with `ctx.call_raw`, to keep the reply's blob rather than
read it, lets go of the hold with `ctx.blob_release(entry.id)`, of one read's line alone with
`ctx.blob_release_lines(program::kernel::read_line(ticket))`,
or of every read's with `ctx.blob_release_lines("read/")`. The ticket is the
one `call.ticket()` answers on the `Call` that `ctx.call_raw` gives: it sends
the call, and a call the host refused to send answers that refusal; then
`call.await`. harness
keeps a read tool's result this way: it puts the blob again on the call's own
line, then lets go of that read's `read/` line. A network with no member seated refuses
the call at once (`not_found`, `reads::unserved`); a query the member's
node refuses answers that refusal, and that answer is what ends the read,
however many blocks it takes. A network whose blocks run an earlier version of
the protocol than core's `Version::UntilAnswered` ends it too once
`reads::WAIT` blocks (64) passed with no answer, refused `exhausted`
(`reads::expired`), so a program that runs there takes that refusal like any
other. A network serves `$reads` from its `READS_FROM` height
(core `host::namespace`), and before it the call goes to no program. On a
`MockChain` the test plays the member: `chain.reads()` lists the open
reads, `chain.answer_read(id)` runs the query as the member does and puts
the reply, `chain.ready_read(id)` holds it and resumes the caller,
`chain.answer_reads()` does both for every read open, `chain.at` past
`made + reads::WAIT` refuses a read as expired, as such an earlier network
does, and
`chain.serve_reads(false)` is a network with no member.

**A run for a later block.** `ctx.schedule(height, target, &op).await` (`scheduler_role::Schedule`)
asks the program bound to the scheduler role to run `target` with `op` at
the end of block `height`, which must be after the current one, and answers
the entry id; `ctx.cancel(entry).await` withdraws it before it runs. The
run comes from your program (`Origin::Program`, your account) with
`cause: Cause::Scheduled { entry }`, so a target that accepts it only from
you checks both, as egress does for its own `Expire`. The scheduler keeps
the run's receipt (`Query::Entry`). On a `MockChain`, seat the scheduler
(`chain.seat::<scheduler::Scheduler>("scheduler")`): moving past a block
with `chain.at` runs what was due in it.

## 7. Describe

A program ships, beside its code, a pure wasm module that turns an op's
bytes into what a person reads: a title and typed fields.
`describe/src/lib.rs` is its one line, `describe::export!(poll::Op);`, which shows an op by its
own shape: its variant as the title and each field by its name. `make wasm-programs` builds that
crate, and packing embeds it. Where an op deserves better words, write them in `lib.rs` and name
the function as the second argument:

```rust
pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::Open { poll_id, channel, question, options } => (
            format!("Open poll {poll_id} in #{channel}"),
            vec![
                field("question", Value::text(question)),
                field("options", Value::List(options.iter().map(Value::text).collect())),
            ],
        ),
        Op::Vote { poll_id, option } => (
            format!("Vote in {poll_id}"),
            vec![field("option", Value::count(u64::from(*option)))],
        ),
        Op::Close { poll_id } => (format!("Close poll {poll_id}"), vec![]),
    };
    describe::Description { title, fields }
}
```

```rust
// describe/src/lib.rs, the poll-describe crate
describe::export!(poll::Op, poll::describe);
```

`Value` is a small vocabulary a reader renders each its own way: `Text`,
`Account(n)` (shown as a name), `Key`, `Program(name)` (a link), `Hash`,
`Amount { value, decimals }` (`Value::count(n)` for a plain integer),
`Time` (ms since the epoch), `Bytes` (`Value::bytes(..)` keeps a preview),
`List`. Title first, as a sentence a person would say ("Post in #design").

What a person has to know before they say yes is more than an op's bytes hold: what stands now, who has to approve, by
when. A program says that as it runs, by the trait `confirming`, and the card shows it above the description
(`crates/sdk/describe/README.md`, "What the card says first").

A program whose ops can take something away from a person, or let a program or an
agent do something on their computer, says which and what, in the
`warning(&Op) -> describe::Description` of a `warning/` crate beside the same one
line:

```rust
// warning/src/lib.rs, the poll-warning crate
use describe::say;
use poll_contract::Op;

describe::export!(Op, warning);

pub fn warning(op: &Op) -> describe::Description {
    match op {
        Op::Close { poll_id } => describe::Description::warning([
            ("en", vec![
                say![format!("Poll {poll_id} closes for good")],
                say!["Nobody can vote in it again."],
            ]),
            ("ko", vec![
                say![format!("투표 {poll_id}번이 끝납니다")],
                say!["다시는 투표할 수 없습니다."],
            ]),
        ]),
        Op::Open { .. } | Op::Vote { .. } => describe::Description::default(),
    }
}
```

When a view asks the person's key to sign such an op, the app shows the
lines on a card of its own and signs nothing until they approve. The app
knows no op of yours: an op you do not mark, or a program with no `warning/`,
goes as any other op does. Match every op, with no `_` arm, so a new one is
decided when it is written. `identity` is the one to read
(`crates/system/identity/warning`), which says its lines from a `pack/`, a file a
language, as every program here does (view SDK README, "The language a view speaks"), and
[describe's README](../../sdk/describe/README.md) has the module's contract.

## 8. Native tests

A program's tests run its real `execute` and `query` natively. There are two
harnesses in `program`, and a third in `conformance` for a program that fills a
role.

**`MockHost`: the program alone.** State, blobs and what the program sent
(output, emissions, events) in maps a test reads. The contexts a test makes
over it are the same types the host makes:

```rust
let host = MockHost::default();
let ada = MockHost::env(PROGRAM).signed(key(ADA), Some(ADA));
Poll::execute(&host.exec(ada), op)?;
let reply = Poll::query(&host.query(MockHost::env(PROGRAM)), query)?;
```

`MockHost::env(program)` is a person's frame, as the chain sends every one
outside genesis: signed by key `[1; 32]`, which holds account 1. A test
moves what it cares about with `Env::signed(key, account)`,
`Env::from_program(program, account)`, `Env::root()` (the chain itself, as
genesis calls `init`) or struct update
(`Env { height: 7, ..MockHost::env(PROGRAM) }`). Siblings answer through
`host.sibling::<chat::Chat>("chat", &chat_host)` (a second host holding
chat's state, asked through chat's own decoding) and the identity role
through `host.identity(profiles)` over a fixed roster. An emitted message
is kept, not run: `host.take_emissions()` shows what left and whether a
reply was wanted. The attack check every program shares:

```rust
let refusal = host.refused(|| Poll::execute(&host.exec(bo), vote("lunch", 0)));
assert_eq!(refusal.code, code::ALREADY_EXISTS);
```

`refused` (and `attempt` for a write that may succeed) asserts a refusal
left the host exactly as it found it: no state, blob, emission, event or
output.

**`MockChain`: several programs, a submission as one frame.** Each program
is seated by name over a host of its own; every seat queries every other;
a submission is run as the kernel runs it: the signer resolved through
identity, the program, then what it emitted, depth first, replies included,
undone whole on a rejection nobody absorbs.

```rust
let mut chain = MockChain::default();
chain.seat::<Poll>(PROGRAM);
chain.seat::<chat::Chat>("chat");
chain.register(PROGRAM, POLL);        // poll's account, as identity registers it
chain.hold(key(ADA), ADA);           // Ada's key holds account 1, a user
chain.submit(Origin::Signed(key(ADA)), "chat", &channel("general", PostPolicy::Open))?;
chain.submit(Origin::Signed(key(ADA)), PROGRAM, &open("lunch", "general"))?;
let reply: Reply = chain.query(PROGRAM, &Query::Poll { poll_id: "lunch".into() })?;
```

With no identity program seated, the chain's roster answers as the role
would (`hold`, `register`, `profile` for a program account and its standing); seat
`identity::Identity` under the id that fills the identity role
(`MockHost::roles()`, or the roles given `MockChain::founded(roles)`) and
the chain asks it instead, and the roster's edits do nothing (identity's own ops seat keys
then). `chain.init(program, &params)` runs `init` as the kernel admits a
program: one frame, what it emits run after it, a refusal undoing it all.
While a program fills the access role, before each op the chain asks the
program's `access` as the kernel does, and when it answers needs, runs the
access role's `Check` on the program seated there (seat `access::Access`
under `"access"`; founded with no access role, it checks nothing, as the
kernel does); and once a run that claimed a
new key, or changed a key the ownership program holds a record for, returns,
the chain asks the program seated at the ownership role, as the kernel does,
before anything the run emitted runs (seat `ownership::Ownership` under
`"ownership"`; with none seated, nothing is guarded);
`chain.at(height, time)` moves the chain to another block. The two tests that matter
for poll: the announcement lands in the frame that opened the poll, and a
room that refuses the line still gets its poll while a refused closing
line fails the close whole.

`crates/app/forge/tests/common/sandbox.rs` is a larger harness on the same
chain (forge and chat, agents, heights).

**`conformance`: a role.** A program that fills `programs`, `validators`,
`identity`, `awaits`, `halo`, `scheduler`, `ownership`, `blobs`, `sessions`,
`access` or `crosspond` speaks that role's bytes: the role's `Op`, `Query`
and `Reply` variants are your enums' first, in order, with the same
fields, and what a node acts or reads itself is `abi::carrier`'s. Take `conformance` as a dev-dependency, implement the role's
`Fixture` (the few things the role leaves to your own ops) and call
`conformance::identity::run(&fixture)` in a test; its
[README](../../testing/conformance/README.md) lists what each role is held
to.

`cargo test -p poll -p poll-contract` runs one program's tests, its contract's among them; `make test` everything.

## 9. The edit loop

```sh
make dev P=poll            # the program's wasm, its native tests
make dev P=poll V=poll-view   # and the view's wasm, gated
```

`make dev` rebuilds what cargo finds stale with the fast profile (the
README's Building), one line per artifact
(`poll  165,724 B` or `unchanged`), gates a rebuilt view (ABI) and runs the
native tests of the crates whose test binaries cargo rebuilt, the program's contract among them. A program
that fails to build for wasm32 fails here; the usual cause is a dependency
that reaches the host or a signing library (`make view-wasm-check` names
them for the crates a view may link).

`make new-view NAME=poll-view` scaffolds the screen over the program's contract
(`Query<poll_contract::Contract>`), a copy of `examples/tally/view`: put what your
`Query` answers and your `Op` does in place of the things it counts, by the design guide
(`crates/sdk/view/DESIGN.md`). Its Cargo.toml says it ships and rides poll
(`[package.metadata.ducktape]`: `ships = true`, `rides = "poll"`): that is how
`make wasm-views` finds it and a founding packs it into poll. Several views may ride one program, each
whole; a program packs one, which its own Cargo.toml then names (`view = "poll-view"`), and
`make wasm-program P=poll V=<view>` packs another of them from the same commit. Where a view's bytes go: `make wasm-why V=poll-view`
(`twiggy top` over a build that keeps its names; `cargo install twiggy`).

`make wasm-modules` builds every program, its describe and warning modules, its schema and every
view under `$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/`, unpacked;
nothing built is committed.

## 10. Founding

`crates/founding` packs each program with its view, describe and warning modules and schema,
and `make wasm-founding` writes the result as `founding.tar.gz`, which
`ducktape init` founds once its `founding.toml` is filled. The bundle's `founding.wasm`
(`crates/founding/procedure`) is the procedure a node runs to found from it. A ducktape
release publishes it (core `ops/README.md`), and its channel's `release.json` names the pack, whose
name is its sha256, and the commit it was built from. `PUBLISHER` is the site this network's people get Ducktape
from (profile's guide, `## Say where people here get Ducktape`):

```sh
curl -fsSL "$PUBLISHER/ducktape/release.json" | jq '{programs, programs_time, pack}'
```

To add poll to it:

1. `crates/founding/founding.toml`: a `[[programs]]` entry, `id = "<publisher>/poll"` (the id it
   runs as, its crate's `PROGRAM`; founding finds its crate, `poll`, by the name after the `/`),
   `code = "poll.wasm"` (and `params = …` if `init` takes any). It never names `roles`: poll fills
   none, and a program that fills one states it in its code (`const FILLS: &'static [&'static str] =
   &["scheduler"];`). The founding packs into it the view that rides it, poll-view. poll is offered
   in `catalog.toml` too (title and line), at the same place in both files, after every program its
   `init` calls: the build refuses a founding out of the catalog's order or one that leaves out a
   program a founded one needs. What poll needs is its own `Program::REQUIRES`, never this file's. A
   program its view reads but that a network may not run is offered only where the roster lists it,
   and named in the view's `asks_first` (`[package.metadata.ducktape]`); the build refuses a founded
   view that reads an absent program without saying so.
2. `make wasm-founding WASM_PROFILE=fast`, then core's `ducktape run --programs` on the folder it
   wrote and an empty workspace, founds a fresh network on this machine with the program admitted
   at genesis and its account registered with identity
   ([development.md](../../../docs/development.md), "Loop").

A program no founder should be offered yet stands in `catalog.toml` under `[[left_out]]` instead,
with why: the build refuses a program that is in neither place, so one can't be forgotten.

A hook is also named in both files' top-level `hooks = [...]`, as
`activity` is.

Each program a founding packs, and each view it lists with no program behind it,
carries the commit it was built from as its `ducktape.source` section, and a pack
that cannot name one fails. The programs role answers it for
every program that runs (`Carries` with `program::source::SECTION`, or `Sources` read out of it), so a network says which commit each program's code
came from, from its first block. Before scheduling new code over a running program, `schema-diff`
(`cargo run -p pack --bin schema-diff`) compares its interface with the running code's: an op
or query that only grew at its end is safe, anything marked `!` breaks the
bytes clients and stored ops already hold, or is an op or a query that is gone.
`schema-diff --sent VIEW LIVE` turns it around for a program that calls
another: VIEW is the callee's interface as the caller was built against it
(its `.schema` at the caller's commit), LIVE the callee's running code, and
`!` marks an op or query variant the caller can send that the running callee
doesn't read; a variant only the callee knows is `+`, since it is never sent.
`schema-diff --decoded VIEW LIVE` checks the callee's replies the other way
round: there `+` marks a reply variant the running callee can send that the
caller doesn't read, so a `+` breaks as much as a `!` does.
`schema-diff --met VIEW LIVE` sorts both by request: each op and query of VIEW
that LIVE reads otherwise or answers otherwise, with the first difference it
meets, so a caller that sends none of them meets nothing. Which replies answer
a query it reads from LIVE's section `ducktape.answers`
([the SDK's README](../../sdk/program/README.md)).
`schema-diff --back LIVE NEW` ends in one line for whoever has to put LIVE back in a hurry:
`way back: yes`, `no` or `unknown`, and why. It reads each table as LIVE's code does, so what LIVE passes
over in a row is no obstacle, and it says `unknown` where the two leave it open: a new walk, or a table NEW let go of.

Whether the new code still gets along with everything beside it, `runs-together RUNNING NAME NEW` says
(`cargo run -p pack --bin runs-together`). RUNNING lists what the network runs, each code with its file, the roles it
fills and the names it had. Whom a code calls, whom its view asks and what it answers are read from the codes
themselves, by a role, a trait or a name alike, so nobody lists who reads whom. It names whoever would get no answer it
can read once NAME runs NEW, and NEW itself where it was built for a newer program than the one that runs; what was so
before it leaves out. Without NAME and NEW it names all there is of that on the network now. It judges by
`program::schema::judge`, as release and the Software page do for a network that takes updates, and by one rule of
programs' own landing: a program that asks a role by a trait, and the program that fills it, speak a version in common.
Where they don't, the line is `<asker> cannot land beside <filler>`, whoever built the asker, and the two land in one
block or not at all.

A program added to a running network goes through the programs role instead
(`ducktape blob put --kind program --wait`, then `Schedule` with `blocks`
of at least `NOTICE` and `expected: None`; [roles.md](../../../docs/roles.md), "Updating a program"): its `init` runs with the scheduled params when the height comes.
A program takes roles by `Change::Publish` with its roles, which only the
validators' vote may do; once it fills them, its holder `Set`s its code like
any program's.

A `Set` over a program that runs swaps its code and runs no `init`: the kernel calls the
new code's `Program::upgraded` in its place ([roles.md](../../../docs/roles.md), "Updating a
program"). Params a program needs at every run are read at the run, never kept from
`init`: it asks the programs role `Program(<its own id>)` and decodes the entry's params,
as files reads its namespace roots (`files_contract::paths::Roots::read`). A `Set` that
names other params changes them from the next run on.

A program kept in a repository of its own packs the same way, with
`tools/pack.sh` ([development.md](../../../docs/development.md), "Building"): the same parts, embedded in the
same order by the same `crates/sdk/pack`, so its code reads as a
founding's does to `network_schema`, `Sources`, `schema-diff` and release's judge.

## 11. Signatures to copy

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

## 12. Traps

- An `Op` appended by an update needs its entry in `RETURNS` too, when it returns something: the contract takes it from
  `#[tool_op(returns = ..)]`, and a contract that says otherwise than its program fails the pack.
- An `Op` whose work goes on after its answer says `ends = later` and ends that work once, on every way it can stop
  ([awaits](../awaits/README.md)).
- A field added to an existing variant changes its bytes. That's a new variant.
- An owned row deleted and written again belongs to its new writer.
- A view whose SDK pin is older than a reply it reads can't decode it.
- A build without `--locked` can move the lock and the bytes. `tools/pack.sh` builds with it.
- A test that presses keys focuses the node first, and every frame a view test reaches passes the accessibility audit.
