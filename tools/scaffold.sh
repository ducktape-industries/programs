#!/bin/sh
# `make new-program NAME=x` / `make new-view NAME=x-view`, from the repo root: a program in valset's shape (its
# library, its contract/ crate, which whatever speaks to it links, and its program/ and describe/ crates, the two wasm it ships) or
# a view in members-view's shape under crates/app, which every list finds by its folder; a program adds its
# line to founding's Cargo.toml. `make scaffold-check` builds and tests both. Usage: tools/scaffold.sh program <name> | view <name>-view
set -eu
kind=$1
name=$2
dir=crates/app/$name
case "$name" in
    *[!a-z0-9-]* | -* | *-) echo "$name: a crate name is lowercase words joined by '-'" >&2; exit 1 ;;
esac
test ! -e "$dir" || { echo "$dir exists" >&2; exit 1; }
snake=$(echo "$name" | tr - _)

FOUNDING=crates/sdk/founding/Cargo.toml
LINKS='^[a-z0-9-]+ = \{ path = "\.\./\.\./(system|app|halo-extension-[a-z0-9-]+)/'

program() {
    tail -n 1 "$FOUNDING" | grep -Eq "$LINKS" || { echo "$FOUNDING: its program links are not its last lines; nothing was written. Fix $0." >&2; exit 1; }
    # The program type: TitleCase of the program name.
    title=$(echo "$name" | awk -F- '{ for (i = 1; i <= NF; i++) printf "%s%s", toupper(substr($i, 1, 1)), substr($i, 2) }')
    mkdir -p "$dir/src" "$dir/contract/src" "$dir/program/src" "$dir/describe/src"
    cat > "$dir/program/Cargo.toml" <<EOF
[package]
name = "$name-program"
version.workspace = true
edition.workspace = true
license.workspace = true

[lib]
crate-type = ["cdylib"]

[dependencies]
$name = { path = ".." }
program = { path = "../../../sdk/program" }
EOF
    cat > "$dir/program/src/lib.rs" <<EOF
//! The \`$name\` program's wasm: its exports over the \`$name\` crate.
program::export!($snake::$title);
EOF
    cat > "$dir/describe/Cargo.toml" <<EOF
[package]
name = "$name-describe"
version.workspace = true
edition.workspace = true
license.workspace = true

[lib]
crate-type = ["cdylib"]

[dependencies]
describe = { path = "../../../sdk/describe" }
$name = { path = ".." }
EOF
    cat > "$dir/describe/src/lib.rs" <<EOF
//! The \`$name\` program's \`ducktape.describe\` module: \`alloc\` and \`describe\` over \`$snake::describe\`.
describe::export!($snake::Op, $snake::describe);
EOF
    cat > "$dir/Cargo.toml" <<EOF
[package]
name = "$name"
version.workspace = true
edition.workspace = true
license.workspace = true

[dependencies]
$name-contract = { path = "contract" }
describe = { path = "../../sdk/describe" }
program = { path = "../../sdk/program" }
store = { path = "../../sdk/store" }
EOF
    cat > "$dir/contract/Cargo.toml" <<EOF
[package]
name = "$name-contract"
version.workspace = true
edition.workspace = true
license.workspace = true

[dependencies]
borsh = { workspace = true }
program = { path = "../../../sdk/program" }

[dev-dependencies]
describe = { path = "../../../sdk/describe" }
EOF
    cat > "$dir/contract/src/lib.rs" <<EOF
//! The \`$name\` program's contract: the ops it takes and the questions it answers, for whoever
//! speaks to it. Any program that honours it can stand behind it.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub const PROGRAM: &str = "$name";

/// What a view, the app or another program names this program by.
pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Op {
    Bump { by: u64 },
}

/// A read. Each variant names the reply that answers it, so a view asks
/// it alone (\`host.query(${snake}_contract::ask::Count)\`) and gets that reply.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Ask)]
#[ask(Contract)]
pub enum Query {
    #[ask(Reply::Count(u64))]
    Count,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Count(u64),
}

// Old op bytes are described with the current code (\`describe\`): the op
// enum only grows at its end. Append a new variant here; never reorder, and
// never delete one: retire it (crates/system/programs/README.md, "Retire, never delete").
#[test]
fn op_variants_only_append() {
    assert_eq!(describe::variants::<Op>(), ["Bump"]);
}
EOF
    cat > "$dir/src/lib.rs" <<EOF
//! The \`$name\` program: one count, to be replaced by what it keeps. Its
//! wasm is its program/ and describe/ crates', and whatever speaks to it links
//! its contract/ alone. The layout, in reading order:
//!
//! - \`contract/src/lib.rs\`: the types on the wire, all borsh, and \`Contract\`,
//!   which a view or another program names this one by
//! - \`lib.rs\` (here): [\`describe()\`]
//! - \`program.rs\`: [\`$title\`], the program: one match over every op and
//!   one over every query
//! - \`rules.rs\`: what each op checks and writes, over \`store\`
//! - \`tests.rs\`: the program natively over \`program::MockHost\`
mod program;
mod rules;
#[cfg(test)]
mod tests;

pub use ${snake}_contract::*;
pub use program::$title;

/// An op as a person reads it: a title and its fields. The source of the
/// \`ducktape.describe\` module this program ships (its describe/ crate).
pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::Bump { by } => (
            format!("Bump by {by}"),
            vec![field("by", Value::count(*by))],
        ),
    };
    describe::Description { title, fields }
}
EOF
    cat > "$dir/src/program.rs" <<EOF
//! The program: every op and every query, each handed to its rule.

use ::program::{Error, ExecCtx, Program, QueryCtx};

use crate::rules::{bump, count};
use crate::{PROGRAM, Op, Query, Reply};

pub struct $title;

impl Program for $title {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        // A write acts as an account: a key that holds none is refused.
        ctx.sender()?;
        match op {
            Op::Bump { by } => bump(ctx, by),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Count => Reply::Count(count(ctx)?),
        })
    }
}
EOF
    cat > "$dir/src/rules.rs" <<EOF
// The rules: what each op checks, then what it writes. A rule checks before
// it writes, so a refusal needs no rollback.

use ::program::{Error, ExecCtx, QueryCtx};
use store::Item;

/// The one value this program keeps.
const COUNT: Item<u64> = Item::new("count");

pub(crate) fn bump(ctx: &ExecCtx, by: u64) -> Result<(), Error> {
    COUNT.update(ctx, |count| *count = count.saturating_add(by))?;
    Ok(())
}

pub(crate) fn count(ctx: &QueryCtx) -> Result<u64, Error> {
    Ok(COUNT.get(ctx)?.unwrap_or_default())
}
EOF
    cat > "$dir/src/tests.rs" <<EOF
// The program natively over \`program::MockHost\`, as the host runs it.

use ::program::{Env, MockHost, Program, code};

use crate::{$title, PROGRAM, Op, Query, Reply};

/// \`MockHost::env\` is a person's frame: signed by key \`[1; 32]\`, which
/// holds account 1. The chain's own is \`.root()\`.
#[test]
fn bumps_add_up_and_read_back() {
    let host = MockHost::default();
    let first = host.exec(MockHost::env(PROGRAM));
    $title::execute(&first, Op::Bump { by: 2 }).unwrap();
    let later = Env {
        height: 2,
        ..MockHost::env(PROGRAM)
    };
    $title::execute(&host.exec(later), Op::Bump { by: 3 }).unwrap();
    let count = $title::query(&host.query(MockHost::env(PROGRAM)), Query::Count).unwrap();
    assert_eq!(count, Reply::Count(5));
}

#[test]
fn a_key_that_holds_no_account_writes_nothing() {
    let host = MockHost::default();
    let unheld = MockHost::env(PROGRAM).signed([2u8; 32], None);
    let refusal = host.refused(|| $title::execute(&host.exec(unheld), Op::Bump { by: 1 }));
    assert_eq!(refusal.code, code::UNAUTHORIZED);
}
EOF
    { grep -Ev "$LINKS" "$FOUNDING"; { grep -E "$LINKS" "$FOUNDING"; echo "$name = { path = \"../../app/$name\" }"; } | LC_ALL=C sort; } > "$FOUNDING.new"
    mv "$FOUNDING.new" "$FOUNDING"
    cat <<EOF
$dir/{Cargo.toml,src/{lib,program,rules,tests}.rs}, $dir/{contract,program,describe}/{Cargo.toml,src/lib.rs} and its line in $FOUNDING; the workspace, the Makefile and founding find it by its folder.
Next:
  1. write the contract (Op/Query/Reply in contract/src/lib.rs), describe() in lib.rs, the program in program.rs, its rules in rules.rs; \`make dev P=$name\` builds and tests it
  2. \`make new-view NAME=$name-view\` for its screen
  3. found it: a [[programs]] entry (id "$name", code "$snake.wasm") in crates/sdk/founding/founding.toml, and in qa's founding.toml
     (code "@PROGRAMS@/$snake.wasm"); a founding packs into it the view that rides it (step 2 writes one)
  4. \`INTERFACES_WRITE=1 cargo test -p founding --test schema\` writes its interface, crates/sdk/founding/interfaces/$name.schema, which its change commits
EOF
}

view() {
    case "$name" in *-view) ;; *) echo "$name: a view is named <program>-view" >&2; exit 1 ;; esac
    program=${name%-view}
    program_snake=$(echo "$program" | tr - _)
    test -d "crates/app/$program" || { echo "crates/app/$program is not there: make new-program NAME=$program first" >&2; exit 1; }
    upper=$(echo "$program_snake" | tr a-z A-Z)
    # The view type: TitleCase of the program name.
    title=$(echo "$program" | awk -F- '{ for (i = 1; i <= NF; i++) printf "%s%s", toupper(substr($i, 1, 1)), substr($i, 2) }')
    mkdir -p "$dir/src"
    cat > "$dir/Cargo.toml" <<EOF
[package]
name = "$name"
edition.workspace = true
version.workspace = true
license.workspace = true
publish = false

# A Rust-authored view, exported as a dynamically loaded wasm module by
# \`export_view!\`; \`unsafe_code\` is not forbidden only because the module
# exports need \`#[unsafe(export_name)]\`.
[lib]
crate-type = ["cdylib"]

[dependencies]
view = { path = "../../sdk/view" }
# The program's contract: its types and the name this view speaks to it
# by, never its code.
$program-contract = { path = "../$program/contract" }
serde.workspace = true

[dev-dependencies]
serde_json.workspace = true

[package.metadata.ducktape]
ships = true
rides = "$program"
EOF
    cat > "$dir/src/lib.rs" <<EOF
//! $title: the count the \`$program\` program keeps, re-read on every live
//! bump of the program.
// every SDK name this file writes: gpui's (elements, styles, \`Render\`,
// \`Context\`, \`Window\`), the view's (\`View\`, \`Loadable\`, \`Host\`,
// \`Error\`, \`export_view!\`) and the methods' (\`Capability\`, \`Changes\`)
use view::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Default)]
pub struct $title {
    count: Loadable<u64>,
    /// A child entity. The snapshot carries this root alone, so \`attach\`
    /// builds its children on every mount.
    #[serde(skip)]
    heading: Option<Entity<Heading>>,
}

/// The heading, as a child entity: state and a render of its own, built
/// with \`cx.new\` and placed in the tree by its handle; no \`View\`, no
/// snapshot.
struct Heading {
    text: SharedString,
}

impl View for $title {
    const NAME: &'static str = "$title";
    const DESCRIPTION: &'static str = "The count the $program program keeps.";
    const CAPABILITIES: &'static [Capability] = &[Capability::Program];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(480.);

    /// Follows the program and reads the count: on the first mount and
    /// after every redeploy, which restores the view from its snapshot.
    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<Changes<${program_snake}_contract::Contract>>((), |view, _, cx| view.read(cx))
            .detach();
        self.read(cx);
        self.heading = Some(cx.new(|_| Heading {
            text: "$title".into(),
        }));
    }
}

impl Render for Heading {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("$program-title")
            .text_size(px(16.))
            .font_weight(view::FontWeight::SEMIBOLD)
            .role(view::Role::Heading)
            .aria_level(1)
            .child(self.text.clone())
    }
}

impl Render for $title {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let body = match &self.count {
            Loadable::Idle | Loadable::Loading(_) => "Reading…".to_owned(),
            Loadable::Ready(count) | Loadable::Reloading(count, _) => format!("Count: {count}"),
            Loadable::Failed(refusal) => refusal.message.clone(),
        };
        div()
            .id("$program")
            .flex()
            .flex_col()
            .gap_3()
            .p_5()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_size(px(13.))
            .children(self.heading.clone())
            .child(div().id("$program-body").child(body))
    }
}

impl $title {
    /// One read: the boot, a restore, a live bump. A value already on
    /// screen stays there while it runs, and a bump that lands the same
    /// count draws nothing.
    fn read(&mut self, cx: &mut Context<Self>) {
        cx.load(self, count(cx.host()), |view| &mut view.count);
    }
}

async fn count(host: Host) -> Result<u64, Error> {
    host.query(${program_snake}_contract::ask::Count).await
}

export_view!($title);

#[cfg(test)]
mod tests;
EOF
    cat > "$dir/src/tests.rs" <<EOF
use super::*;
use view::methods::{Change, Query};
use view::testing::TestAppContext;

fn ready() -> TestAppContext {
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<Query<${program_snake}_contract::Contract>>(|_| Ok(${program_snake}_contract::Reply::Count(5)));
    cx.open::<$title>();
    cx.run_until_parked();
    cx
}

/// A live bump re-reads the count; a re-read the program refuses says why,
/// where the count was.
#[test]
fn a_refused_re_read_says_why() {
    let mut cx = ready();
    let bumps = cx.host().stream::<Changes<${program_snake}_contract::Contract>>();
    cx.host()
        .refuse::<Query<${program_snake}_contract::Contract>>("unavailable", "The count cannot be read.");
    bumps.send(Some(Change {
        height: 2,
        keys: Vec::new(),
    }));
    cx.run_until_parked();
    assert!(cx.has_text("The count cannot be read."), "{:?}", cx.texts());
}

/// The ready screen; \`${upper}_SCREEN_EXPORT=1\` also writes its tree for the
/// app's node-less renderer (\`ducktape-app --render-tree <json>\`).
#[test]
fn the_ready_screen_shows_the_count() {
    let cx = ready();
    assert!(cx.has_text("Count: 5"), "{:?}", cx.texts());
    let Some(out) = ::view::testing::screens("${upper}_SCREEN_EXPORT", "$program-screens") else {
        return;
    };
    std::fs::write(
        out.join("01-ready-light.json"),
        serde_json::to_vec(&cx.whole_frame()).unwrap(),
    )
    .unwrap();
    let (width, height) = cx.viewport();
    let listed = serde_json::json!([{ "name": "01-ready-light", "width": width as u32, "height": height as u32, "theme": "light" }]);
    std::fs::write(out.join("manifest.json"), serde_json::to_vec_pretty(&listed).unwrap()).unwrap();
}
EOF
    grep -q 'Count' "crates/app/$program/contract/src/lib.rs" || echo "note: $program has no Query::Count; the screen's count() in $dir/src/lib.rs asks it, so step 1 comes before step 2"
    cat <<EOF
$dir/{Cargo.toml,src/lib.rs,src/tests.rs}; it ships riding $program ([package.metadata.ducktape] in its Cargo.toml).
Next:
  1. replace the screen in src/lib.rs with what the program's Query answers (it asks \`Query::Count\` until then)
  2. \`make dev P=$program V=$name\` tests both natively, then builds them and gates the view (ABI), which needs wasm-tools and python3 on PATH
  3. a founding packs it into $program once founding.toml founds $program; then in qa \`kit up NAME\`
EOF
}

# Each on its own line: `set -e` does not reach into a function run on the
# left of `&&`.
case "$kind" in
    program) program ;;
    view) view ;;
    *) echo "usage: tools/scaffold.sh program <name> | view <name>-view" >&2; exit 1 ;;
esac
# Import order and line width follow the name, so rustfmt has the last word.
if [ "$kind" = program ]; then
    ${CARGO:-cargo} fmt -p "$name" -p "$name-contract" -p "$name-program" -p "$name-describe"
else
    ${CARGO:-cargo} fmt -p "$name"
fi
