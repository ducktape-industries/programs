//! `forge_commit` with forge seated: an agent's commit creates the repository it names, the
//! agent's, and the next one goes on top; a stale base, a repository someone else owns and a
//! commit over forge's bounds are refused in the tool's words, and a new repository's first
//! commit over them in forge's.
use ::program::{Ownership, Party};
use forge::{Bounds, CommitInfo, Revision, TreeInfo};

use super::*;
use crate::schema::tests::{listed, module, packed, tooled};

const TIME_MS: u64 = 1_760_000_000_000;

pub(super) fn bounds(max_objects: u64) -> Bounds {
    Bounds {
        max_objects,
        max_delta_depth: 64,
        max_object_size: 1 << 20,
        push_walk: 1000,
        fetch_walk: 1000,
        merge_cost: 100_000,
        page_size: 128,
        log_walk: 1000,
        tree_walk: 256,
        diff_bytes: 4 << 20,
        blob_bytes: 1 << 20,
        record_bytes: 64 << 10,
    }
}

pub(super) fn forged(max_objects: u64) -> World {
    seated(&bounds(max_objects))
}

fn seated(with: &Bounds) -> World {
    let mut world = world();
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    world.chain.seat_awaiting::<forge::Forge>(forge::PROGRAM);
    registered(&world.chain);
    world.chain.init(forge::PROGRAM, with).unwrap();
    tool_files(&mut world);
    world
}

pub(super) fn registered(chain: &MockChain) {
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: forge::PROGRAM.into(),
    };
    chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
}

pub(super) fn tool_files(world: &mut World) {
    world.chain.seat::<programs::Programs>(programs::PROGRAM);
    let codes = [
        (forge::PROGRAM, tooled::<forge::Forge>()),
        (chat::PROGRAM, tooled::<chat::Chat>()),
        (
            ::conversations::PROGRAM,
            packed::<::conversations::Conversations>(),
        ),
        (files::PROGRAM, tooled::<files::Files>()),
        (PROGRAM, packed::<Harness>()),
    ];
    listed(&world.chain, &codes);
}

fn tools_of(world: &World) -> crate::AgentTools {
    let asked = Query::AgentTools { agent: world.agent };
    let Reply::AgentTools(tools) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("AgentTools answers AgentTools")
    };
    tools
}

#[test]
fn forges_tools_come_with_its_code_and_a_shared_file_of_the_name_takes_ones_place() {
    let world = forged(1000);
    let source = |tools: &crate::AgentTools, name: &str| {
        let tool = tools.tools.iter().find(|tool| tool.name == name);
        tool.map(|tool| tool.source.clone())
    };
    let brought = tools_of(&world);
    assert_eq!(brought.problems, Vec::<String>::new());
    for (name, text) in forge::tool::FILES {
        let Some(crate::ToolSource::Program { program, .. }) = source(&brought, name) else {
            panic!("{name} comes with forge: {brought:?}")
        };
        assert_eq!(program, forge::PROGRAM);
        let words = text.lines().any(|line| line.starts_with("doing = "));
        assert!(words, "{name} says what an agent is doing while it runs");
        let icon = text.lines().any(|line| line.starts_with("icon = "));
        assert!(icon, "{name} says the picture an agent shows while it runs");
    }
    let (name, text) = forge::tool::FILES[0];
    let path = format!("/shared/tools/{name}.toml");
    commit(&world.chain, ADA, &path, text);
    let written = tools_of(&world);
    let Some(crate::ToolSource::File { path: read, .. }) = source(&written, name) else {
        panic!("the shared file takes its place: {written:?}")
    };
    assert_eq!(read, path);
    assert_eq!(written.shadowed, [format!("{name} of {}", forge::PROGRAM)]);
}

#[test]
fn what_programs_bring_is_kept_until_a_program_moves() {
    use crate::tools::file::{BROUGHT, Brought, load};
    let world = forged(1000);
    let ctx = world.chain.host(PROGRAM).exec(world.chain.env(PROGRAM));
    let mut roster = crate::schema::roster(&ctx).unwrap();
    let brings = |roster: &[(String, BlobId)]| {
        let tools = load(&ctx, world.agent, roster).tools.into_iter();
        let brought = |source| matches!(source, crate::ToolSource::Program { .. });
        tools.filter(|tool| brought(tool.source.clone())).count()
    };
    let whole = brings(&roster);
    let marked = Brought {
        roster: roster.clone(),
        tools: Vec::new(),
        problems: vec!["as kept".into()],
    };
    BROUGHT.put(&ctx, &marked);
    assert_eq!(load(&ctx, world.agent, &roster).problems, ["as kept"]);
    roster.retain(|(program, _)| program != forge::PROGRAM);
    let without_forge = brings(&roster);
    assert_eq!(whole - without_forge, forge::tool::FILES.len());
    roster.retain(|(program, _)| ![files::PROGRAM, chat::PROGRAM].contains(&program.as_str()));
    assert!(without_forge > 0);
    assert_eq!(brings(&roster), 0);
}

#[test]
fn a_program_that_moves_has_its_own_code_read_again_and_no_other() {
    use crate::schema::{Section, kept_section};
    use crate::tools::file::load;
    let world = forged(1000);
    let host = world.chain.host(PROGRAM);
    let ctx = host.exec(world.chain.env(PROGRAM));
    let mut roster = crate::schema::roster(&ctx).unwrap();
    let before = load(&ctx, world.agent, &roster).tools.len();
    let moved = module(&[("ducktape.view", b"moved")]);
    let moved = world.chain.put_blob(programs::CODE_KIND, moved).unwrap();
    let reads = || host.borrow().work.blob_reads;
    let start = reads();
    kept_section(&ctx, "another", moved, Section::ToolFiles).unwrap();
    let of_its_own = reads() - start;
    let brings_none = (roster.iter_mut())
        .find(|(program, _)| program == PROGRAM)
        .unwrap();
    brings_none.1 = moved;
    let start = reads();
    assert_eq!(load(&ctx, world.agent, &roster).tools.len(), before);
    assert_eq!(reads() - start, of_its_own);
}

fn turn(chain: &MockChain, height: u64, calls: &[(&str, Value)]) {
    chain.at(height, TIME_MS);
    let uses: Vec<Value> = calls
        .iter()
        .map(|(id, input)| tool_use(id, "forge_commit", input.clone()))
        .collect();
    model_says(chain, Value::Array(uses), "tool_use");
    chain.at(height + 1, TIME_MS);
    for (id, _) in calls {
        let_call_run(chain, id);
    }
}

fn file(path: &str, content: &str) -> Value {
    json!({ "path": path, "content": content })
}

fn ask(chain: &MockChain, query: forge::Query) -> forge::Reply {
    chain.query(forge::PROGRAM, &query).unwrap()
}

pub(super) fn log(chain: &MockChain, repo: &str) -> Vec<CommitInfo> {
    let asked = forge::Query::Log {
        repo: repo.into(),
        from: Revision::Ref(b"refs/heads/main".to_vec()),
        exclude: None,
        page: PageRequest::first(16),
    };
    let forge::Reply::Log { page, .. } = ask(chain, asked) else {
        panic!("a log answers Log")
    };
    page.items
}

fn entries(chain: &MockChain, repo: &str, at: &str, path: &str) -> Vec<TreeInfo> {
    let asked = forge::Query::Tree {
        repo: repo.into(),
        at: at.into(),
        path: path.as_bytes().to_vec(),
        page: PageRequest::first(16),
    };
    let forge::Reply::Tree { page, .. } = ask(chain, asked) else {
        panic!("a tree answers Tree")
    };
    page.items
}

pub(super) fn names(
    chain: &MockChain,
    repo: &str,
    at: &str,
    path: &str,
) -> Vec<(String, forge::EntryKind)> {
    entries(chain, repo, at, path)
        .into_iter()
        .map(|TreeInfo { name, kind, .. }| (String::from_utf8(name).unwrap(), kind))
        .collect()
}

fn oid_of(chain: &MockChain, repo: &str, at: &str, name: &str) -> String {
    entries(chain, repo, at, "")
        .into_iter()
        .find(|entry| entry.name == name.as_bytes())
        .unwrap()
        .oid
}

fn committed(text: &str) -> String {
    let said: Value = serde_json::from_str(text).unwrap();
    said["commit"].as_str().unwrap().to_owned()
}

#[test]
fn an_agent_commits_to_a_repository_it_creates_and_then_on_top_of_its_commit() {
    use forge::EntryKind::{Directory, Executable, File};
    let world = forged(10_000);
    let chain = &world.chain;
    let thread = world.opened("m1", "start a repo", Some(WINDOW));
    let start = json!({
        "repo": "notes",
        "files": [
            file("README.md", "# Notes\n"),
            { "path": "bin/run.sh", "content": "echo ok\n", "executable": true },
            file("src/main.rs", "fn main() {}\n"),
        ],
        "message": "Start the notes",
    });
    turn(chain, 3, &[("c1", start)]);
    let (text, failed) = result_of(chain, thread, "c1");
    assert!(!failed, "{text}");
    let said: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        (
            said["ok"].clone(),
            said["pushed"].clone(),
            said["parent"].clone()
        ),
        (json!(true), json!("refs/heads/main"), Value::Null)
    );
    let forge::Reply::Repo { repo, .. } = ask(
        chain,
        forge::Query::Repo {
            repo: "notes".into(),
        },
    ) else {
        panic!()
    };
    assert_eq!(repo.repo.owner, Principal::Account(world.agent));
    let [started] = log(chain, "notes").try_into().unwrap();
    assert_eq!(started.parents, Vec::<String>::new());
    assert_eq!(said["commit"], json!(started.oid));
    assert_eq!(started.message, b"Start the notes\n");
    assert_eq!(started.author, started.committer);
    assert_eq!(
        (
            started.author.name.as_slice(),
            started.author.email.clone(),
            started.author.time
        ),
        (
            b"Scout".as_slice(),
            format!("{}@net", world.agent).into_bytes(),
            1_760_000_000
        )
    );
    assert_eq!(
        names(chain, "notes", &started.oid, ""),
        [
            ("README.md".to_owned(), File),
            ("bin".to_owned(), Directory),
            ("src".to_owned(), Directory)
        ]
    );
    assert_eq!(
        names(chain, "notes", &started.oid, "bin"),
        [("run.sh".to_owned(), Executable)]
    );

    let next = json!({
        "repo": "notes",
        "files": [file("src/lib.rs", "pub fn notes() {}\n")],
        "remove": ["bin"],
        "message": "Code, no scripts",
    });
    let stale = json!({
        "repo": "notes",
        "files": [file("late.md", "late\n")],
        "message": "Late",
        "base": started.oid,
    });
    turn(chain, 5, &[("c2", next), ("c3", stale)]);
    let (text, failed) = result_of(chain, thread, "c2");
    assert!(!failed, "{text}");
    let log = log(chain, "notes");
    assert!(log.len() == 2 && log.contains(&started), "{log:?}");
    let second = log.iter().find(|commit| *commit != &started).unwrap();
    assert_eq!(second.parents, std::slice::from_ref(&started.oid));
    assert_eq!(
        names(chain, "notes", &second.oid, ""),
        [
            ("README.md".to_owned(), File),
            ("src".to_owned(), Directory)
        ]
    );
    assert_eq!(
        names(chain, "notes", &second.oid, "src"),
        [("lib.rs".to_owned(), File), ("main.rs".to_owned(), File)]
    );
    let (text, failed) = result_of(chain, thread, "c3");
    assert!(failed && text.starts_with(code::STALE), "{text}");
    assert!(text.contains(&second.oid), "{text}");
}

#[test]
fn a_repository_someone_else_owns_takes_the_agents_commit_while_its_list_lets_anyone_and_naming_harness_lets_no_agent()
 {
    let world = forged(10_000);
    let chain = &world.chain;
    let create = forge::Op::Create {
        repo: "ada".into(),
        hash: ::program::HashKind::Sha1,
    };
    chain.submit(signed(ADA), forge::PROGRAM, &create).unwrap();
    let anyone = ownership::Op::Create {
        name: "anyone".into(),
        write: ownership::Writers::Anyone,
    };
    let made = chain
        .submit(signed(ADA), ownership::PROGRAM, &anyone)
        .unwrap();
    let relink = ownership::Op::Relink {
        program: forge::PROGRAM.into(),
        key: forge::owned_repo_key("ada"),
        policy: abi::decode(&made).unwrap(),
    };
    chain
        .submit(signed(ADA), ownership::PROGRAM, &relink)
        .unwrap();
    set_list(
        chain,
        ADA,
        forge::PROGRAM,
        forge::repo_key("ada"),
        Ownership::Anyone,
    );
    let thread = world.opened("m1", "write to ada", Some(WINDOW));
    let commit = |message: &str| json!({ "repo": "ada", "files": [file("notes.md", message)], "message": message });
    turn(chain, 3, &[("c1", commit("open"))]);
    let (text, failed) = result_of(chain, thread, "c1");
    assert!(!failed, "{text}");

    set_list(
        chain,
        ADA,
        forge::PROGRAM,
        forge::repo_key("ada"),
        Ownership::Owner,
    );
    turn(chain, 5, &[("c2", commit("not now"))]);
    let (text, failed) = result_of(chain, thread, "c2");
    assert!(failed && text.starts_with(code::UNAUTHORIZED), "{text}");

    let harness = Ownership::Listed(vec![Party::Program(PROGRAM.into())]);
    set_list(chain, ADA, forge::PROGRAM, forge::repo_key("ada"), harness);
    turn(chain, 7, &[("c3", commit("as harness"))]);
    let (text, failed) = result_of(chain, thread, "c3");
    assert!(failed && text.starts_with(code::UNAUTHORIZED), "{text}");
    let messages: Vec<Vec<u8>> = log(chain, "ada")
        .into_iter()
        .map(|commit| commit.message)
        .collect();
    assert_eq!(messages, [b"open\n".to_vec()]);
}

#[test]
fn a_commit_over_forges_bounds_is_refused_in_the_tools_words() {
    let world = forged(4);
    let chain = &world.chain;
    let thread = world.opened("m1", "write a lot", Some(WINDOW));
    let one = json!({ "repo": "notes", "files": [file("a.md", "a")], "message": "one" });
    turn(chain, 3, &[("c1", one)]);
    assert!(!result_of(chain, thread, "c1").1);
    let three = json!({
        "repo": "notes",
        "files": [file("b.md", "b"), file("c.md", "c"), file("d.md", "d")],
        "message": "three",
    });
    turn(chain, 5, &[("c2", three)]);
    let (text, failed) = result_of(chain, thread, "c2");
    assert!(failed && text.starts_with(code::CAPACITY), "{text}");
    assert!(text.contains("at most 4"), "{text}");
    assert_eq!(log(chain, "notes").len(), 1);
}

#[test]
fn a_first_commit_over_forges_bounds_fails_and_leaves_no_repository() {
    let world = forged(4);
    let chain = &world.chain;
    let thread = world.opened("m1", "write a lot", Some(WINDOW));
    let three = json!({
        "repo": "notes",
        "files": [file("a.md", "a"), file("b.md", "b"), file("c.md", "c")],
        "message": "three",
    });
    turn(chain, 3, &[("c1", three)]);
    let (text, failed) = result_of(chain, thread, "c1");
    assert!(failed && text.starts_with(code::CAPACITY), "{text}");
    assert!(text.contains("commit fewer files at a time"), "{text}");
    let asked = forge::Query::Repo {
        repo: "notes".into(),
    };
    let missing = chain
        .query::<_, forge::Reply>(forge::PROGRAM, &asked)
        .unwrap_err();
    assert_eq!(missing.code, code::NOT_FOUND, "{}", missing.message);
}

#[test]
fn an_edit_reaches_a_file_larger_than_forge_serves_in_one_read() {
    let world = seated(&Bounds {
        blob_bytes: 64,
        ..bounds(10_000)
    });
    let chain = &world.chain;
    let thread = world.opened("m1", "edit a long file", Some(WINDOW));
    let long: String = (0..40).map(|n| format!("line {n}\n")).collect();
    let start = json!({ "repo": "notes", "files": [file("long.md", &long)], "message": "long" });
    turn(chain, 3, &[("c1", start)]);
    let (text, failed) = result_of(chain, thread, "c1");
    assert!(!failed, "{text}");
    let started = committed(&text);
    let edit = |id: &str, from: &str, to: &str| {
        (
            id.to_owned(),
            json!({
                "repo": "notes",
                "files": [{ "path": "long.md", "edits": [{ "replace": from, "with": to }] }],
                "message": id,
            }),
        )
    };
    let (id, input) = edit("c2", "line 37\n", "line thirty-seven\n");
    turn(chain, 5, &[(&id, input)]);
    let (text, failed) = result_of(chain, thread, "c2");
    assert!(!failed, "{text}");
    let edited = committed(&text);
    let (id, input) = edit("c3", "line 37\n", "again\n");
    turn(chain, 7, &[(&id, input)]);
    let (text, failed) = result_of(chain, thread, "c3");
    assert!(failed, "the first edit replaced the span: {text}");
    let (id, input) = edit("c4", "line thirty-seven\n", "line 37\n");
    turn(chain, 9, &[(&id, input)]);
    let (text, failed) = result_of(chain, thread, "c4");
    assert!(!failed, "{text}");
    let restored = committed(&text);
    assert_eq!(log(chain, "notes").len(), 3);
    let long_at = |at: &str| oid_of(chain, "notes", at, "long.md");
    assert_ne!(long_at(&edited), long_at(&started));
    assert_eq!(long_at(&restored), long_at(&started));
}

#[test]
fn an_edit_of_a_large_file_with_a_binary_range_is_refused_and_the_branch_stays() {
    let world = seated(&Bounds {
        blob_bytes: 64,
        ..bounds(10_000)
    });
    let chain = &world.chain;
    let thread = world.opened("m1", "edit a mixed file", Some(WINDOW));
    let head: String = (0..10).map(|n| format!("line {n}\n")).collect();
    let mixed = format!("{head}\0tail\n");
    let start = json!({ "repo": "notes", "files": [file("mixed.md", &mixed)], "message": "mixed" });
    turn(chain, 3, &[("c1", start)]);
    let (text, failed) = result_of(chain, thread, "c1");
    assert!(!failed, "{text}");
    let started = committed(&text);
    let edit = json!({
        "repo": "notes",
        "files": [{ "path": "mixed.md", "edits": [{ "replace": "line 1\n", "with": "line one\n" }] }],
        "message": "edit",
    });
    turn(chain, 5, &[("c2", edit)]);
    let (text, failed) = result_of(chain, thread, "c2");
    assert!(failed, "{text}");
    assert!(
        text.contains(
            "mixed.md is binary in bytes 64..76: it can't be edited by span; write it whole"
        ),
        "{text}"
    );
    let heads: Vec<String> = log(chain, "notes")
        .into_iter()
        .map(|commit| commit.oid)
        .collect();
    assert_eq!(heads, [started]);
}
