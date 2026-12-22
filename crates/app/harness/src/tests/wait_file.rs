//! Waits on a files path: a commit that changes the path (or anything below a directory), makes it
//! or removes it wakes the conversation once, at once if it came between the read the wait names and
//! the wait; a commit elsewhere wakes nothing, and files is watched only while such a wait is open.
use super::schedule::{answered, refused, schemed, turn};
use super::*;

fn waited(chain: &MockChain, thread: u64, call: &str) -> u64 {
    answered(chain, thread, call)["wait"].as_u64().unwrap()
}

fn wakes(chain: &MockChain, thread: u64) -> Vec<String> {
    frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .filter_map(|body| match body {
            body @ Body::Harness { .. } => Some(body.text()),
            _ => None,
        })
        .collect()
}

fn head(chain: &MockChain) -> Option<BlobId> {
    match chain.query(files::PROGRAM, &files::Query::Head).unwrap() {
        files::Reply::Head(head) => head.map(|row| row.id),
        other => panic!("{other:?}"),
    }
}

fn file(path: &str, seen: BlobId) -> Value {
    json!({ "event": { "file": { "path": path, "seen": abi::hex(seen.digest()) } } })
}

fn watching(chain: &MockChain) -> bool {
    let asked = ::subscriptions_contract::Query::Subscribers {
        address: ducklink::path(files::PROGRAM, &[]).unwrap(),
        page: PageRequest::every(),
    };
    let ::subscriptions_contract::Reply::Subscribers(page) =
        chain.query(::subscriptions::PROGRAM, &asked).unwrap()
    else {
        panic!("Subscribers answers a page")
    };
    page.items.iter().any(|program| program == wake::PROGRAM)
}

pub(super) fn remove(chain: &MockChain, key: &[u8], path: &str) -> BlobId {
    let commit = files::Op::Commit {
        base: head(chain),
        message: "tidy".into(),
        changes: vec![files::Change::Remove { path: path.into() }],
    };
    abi::decode(&chain.submit(signed(key), files::PROGRAM, &commit).unwrap()).unwrap()
}

fn words(
    wait: u64,
    path: &str,
    how: &str,
    snapshot: BlobId,
    by: AccountNumber,
    said: &str,
) -> String {
    let snapshot = abi::hex(snapshot.digest());
    format!(
        "harness wait-over wait={wait}\n{path} {how} in files snapshot {snapshot} by account {by} (\"{said}\")"
    )
}

#[test]
fn a_wait_for_a_file_wakes_once_when_a_commit_changes_it() {
    let world = schemed();
    let chain = &world.chain;
    let read = commit(chain, ADA, "/shared/tools/warm-pod", "duckpond-1\n");
    let thread = world.opened("m1", "tell me when the warm pod changes", Some(WINDOW));
    assert!(!watching(chain), "no file wait, no watch");
    turn(
        &world,
        3,
        &[("w1", "wait_for", file("/shared/tools/warm-pod", read))],
    );
    let wait = waited(chain, thread, "w1");
    assert!(
        watching(chain),
        "harness hears files while the wait is open"
    );

    chain.at(5, 0);
    commit(chain, ADA, "/shared/tools/other", "x");
    assert!(
        wakes(chain, thread).is_empty(),
        "a commit elsewhere wakes nothing"
    );
    let snapshot = commit(chain, ADA, "/shared/tools/warm-pod", "duckpond-2\n");
    let [wake] = wakes(chain, thread).try_into().expect("one wake");
    let path = "/shared/tools/warm-pod";
    let said = words(wait, path, "changed", snapshot, world.ada, "configure");
    assert_eq!(wake, said);
    assert!(
        !watching(chain),
        "the last file wait over, harness stops hearing files"
    );

    chain.at(6, 0);
    commit(chain, ADA, "/shared/tools/warm-pod", "duckpond-3\n");
    assert_eq!(wakes(chain, thread).len(), 1, "it wakes once");
}

#[test]
fn a_wait_for_a_directory_wakes_on_a_change_below_it_and_one_for_a_path_when_it_is_made() {
    let world = schemed();
    let chain = &world.chain;
    let read = commit(chain, ADA, "/shared/jobs/a.md", "a");
    let thread = world.opened("m1", "watch the jobs", Some(WINDOW));
    let calls = [
        ("w1", "wait_for", file("/shared/jobs", read)),
        ("w2", "wait_for", file("/shared/new.md", read)),
    ];
    turn(&world, 3, &calls);
    let (dir, made) = (waited(chain, thread, "w1"), waited(chain, thread, "w2"));

    chain.at(5, 0);
    let below = commit(chain, ADA, "/shared/jobs/b/brief.md", "b");
    let made_at = commit(chain, ADA, "/shared/new.md", "new");
    let told = wakes(chain, thread);
    let first = words(
        dir,
        "/shared/jobs",
        "changed",
        below,
        world.ada,
        "configure",
    );
    let expected = [
        first,
        words(
            made,
            "/shared/new.md",
            "was made",
            made_at,
            world.ada,
            "configure",
        ),
    ];
    assert_eq!(told, expected);
}

#[test]
fn a_removed_path_wakes_its_wait_and_a_cancelled_one_leaves_harness_hearing_files_no_more() {
    let world = schemed();
    let chain = &world.chain;
    let read = commit(chain, ADA, "/shared/tools/warm-pod", "duckpond-1\n");
    let thread = world.opened("m1", "watch two paths", Some(WINDOW));
    let calls = [
        ("w1", "wait_for", file("/shared/tools/warm-pod", read)),
        ("w2", "wait_for", file("/shared/other", read)),
    ];
    turn(&world, 3, &calls);
    let (gone, other) = (waited(chain, thread, "w1"), waited(chain, thread, "w2"));

    chain.at(5, 0);
    world.mention("m2", "drop the second");
    turn(
        &world,
        6,
        &[("c1", "wait_cancel", json!({ "wait": other }))],
    );
    super::schedule::quiet(chain, thread, "c1");
    assert!(watching(chain), "the first wait still needs files");

    chain.at(8, 0);
    let removed = remove(chain, ADA, "/shared/tools/warm-pod");
    let path = "/shared/tools/warm-pod";
    let said = words(gone, path, "was removed", removed, world.ada, "tidy");
    assert_eq!(wakes(chain, thread), [said]);
    assert!(!watching(chain));
}

#[test]
fn a_path_written_between_its_read_and_the_wait_wakes_the_conversation_at_once() {
    let world = schemed();
    let chain = &world.chain;
    let read = commit(chain, ADA, "/shared/jobs/a.md", "a");
    let thread = world.opened("m1", "tell me when the log is written", Some(WINDOW));
    let path = "/shared/jobs/log";
    let written = commit(chain, ADA, path, "done");
    turn(&world, 3, &[("w1", "wait_for", file(path, read))]);
    let wait = waited(chain, thread, "w1");
    let [wake] = wakes(chain, thread).try_into().expect("one wake");
    let said = words(wait, path, "changed", written, world.ada, "configure");
    assert_eq!(wake, format!("{said} before it was armed"));
    assert!(!watching(chain), "nothing is waited for");
}

#[test]
fn an_agent_moves_no_files_watcher() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "move files' watcher", Some(WINDOW));
    let watch = json!({ "program": files::PROGRAM, "op": { "watch": { "deliver": "" } } });
    turn(&world, 3, &[("f1", "network_call", watch)]);
    let text = refused(chain, thread, "f1");
    assert!(text.starts_with(code::UNAUTHORIZED), "{text}");
}
