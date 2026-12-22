//! Waits on forge with forge seated: a ref that moves, a change whose source moves, that closes
//! or merges, each wake their conversation once; a change already ended is refused saying so, and
//! one out of its merge line, or a ref or change moved since it was read, wakes at once.
use super::forge_tools::{answered, head, refusal, seeded, turn, world};
use super::*;

const TIME_MS: u64 = 1_760_000_000_000;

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

fn waited(chain: &MockChain, thread: u64, call: &str) -> u64 {
    answered(chain, thread, call)["wait"].as_u64().unwrap()
}

fn commit(branch: &str, path: &str) -> Value {
    json!({
        "repo": "notes",
        "branch": branch,
        "files": [{ "path": path, "content": "more\n" }],
        "message": path,
    })
}

fn on_ref(branch: &str, seen: &str) -> Value {
    json!({ "event": { "ref": { "repo": "notes", "ref": branch, "seen": seen } } })
}

fn on_change(source: &str) -> Value {
    let seen = json!({ "source": source, "review": 0 });
    json!({ "event": { "change": { "repo": "notes", "n": 1, "seen": seen } } })
}

#[test]
fn a_ref_or_change_that_moved_between_its_read_and_the_wait_wakes_the_conversation_at_once() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "tell me when dev moves", Some(WINDOW));
    seeded(&world, thread);
    let open = json!({ "repo": "notes", "from": "dev", "into": "main", "title": "dev's own" });
    turn(chain, 7, &[("o1", "forge_change_open", open)]);
    let before = head(chain, "notes", "dev");
    turn(chain, 9, &[("c1", "forge_commit", commit("dev", "dev.md"))]);
    let after = head(chain, "notes", "dev");
    let calls = [
        ("w1", "wait_for", on_ref("dev", &before)),
        ("w2", "wait_for", on_change(&before)),
        ("w3", "wait_for", on_ref("dev", &after)),
    ];
    turn(chain, 11, &calls);
    let (moved, pushed) = (waited(chain, thread, "w1"), waited(chain, thread, "w2"));
    waited(chain, thread, "w3");
    let told = [
        format!(
            "harness wait-over wait={moved}\nrefs/heads/dev in notes moved from {before} to {after} before it was armed"
        ),
        format!(
            "harness wait-over wait={pushed}\nchange 1 in notes: its source moved from {before} to {after} before it was armed"
        ),
    ];
    assert_eq!(
        wakes(chain, thread),
        told,
        "the third waits for the next move"
    );
}

#[test]
fn a_wait_for_a_ref_wakes_once_when_it_moves() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "tell me when main moves", Some(WINDOW));
    seeded(&world, thread);
    let before = head(chain, "notes", "main");
    turn(chain, 7, &[("w1", "wait_for", on_ref("main", &before))]);
    let wait = waited(chain, thread, "w1");
    let words = json!([{ "type": "text", "text": "Committed; waiting for main." }]);
    chain.at(9, TIME_MS);
    model_says(chain, words, "end_turn");
    assert!(
        called(chain).is_empty(),
        "the turn ends once the wait's answer is heard too"
    );

    chain.at(9, TIME_MS);
    world.mention("m2", "commit to dev, then main");
    turn(
        chain,
        10,
        &[("c1", "forge_commit", commit("dev", "dev.md"))],
    );
    assert!(wakes(chain, thread).is_empty(), "another ref wakes nothing");
    turn(
        chain,
        12,
        &[("c2", "forge_commit", commit("main", "main.md"))],
    );
    let after = head(chain, "notes", "main");
    let [wake] = wakes(chain, thread).try_into().expect("one wake");
    let words = format!(
        "harness wait-over wait={wait}\nrefs/heads/main in notes moved from {before} to {after} by account {}",
        world.agent
    );
    assert_eq!(wake, words);
    turn(
        chain,
        14,
        &[("c3", "forge_commit", commit("main", "again.md"))],
    );
    assert_eq!(wakes(chain, thread).len(), 1, "it wakes once");
}

#[test]
fn a_wait_for_a_change_wakes_when_its_source_moves_and_when_it_closes_and_an_ended_one_is_refused()
{
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "watch my change", Some(WINDOW));
    seeded(&world, thread);
    let open = json!({ "repo": "notes", "from": "dev", "into": "main", "title": "dev's own" });
    turn(chain, 7, &[("o1", "forge_change_open", open)]);
    let before = head(chain, "notes", "dev");
    turn(chain, 9, &[("w1", "wait_for", on_change(&before))]);
    let first = waited(chain, thread, "w1");

    chain.at(11, TIME_MS);
    world.mention("m2", "push to dev");
    turn(
        chain,
        12,
        &[("c1", "forge_commit", commit("dev", "more.md"))],
    );
    let after = head(chain, "notes", "dev");
    let [moved] = wakes(chain, thread).try_into().expect("one wake");
    let words = format!(
        "harness wait-over wait={first}\nchange 1 in notes: its source refs/heads/dev moved from {before} to {after} by account {}",
        world.agent
    );
    assert_eq!(moved, words);

    turn(chain, 14, &[("w2", "wait_for", on_change(&after))]);
    let second = waited(chain, thread, "w2");
    chain.at(16, TIME_MS);
    world.mention("m3", "close it");
    let close = json!({ "repo": "notes", "number": 1 });
    turn(chain, 17, &[("x1", "forge_change_close", close)]);
    let told = wakes(chain, thread);
    let closed = format!(
        "harness wait-over wait={second}\nchange 1 in notes was closed by account {}",
        world.agent
    );
    assert_eq!(told.len(), 2, "{told:?}");
    assert!(told[1].starts_with(&closed), "{told:?}");

    turn(chain, 19, &[("w3", "wait_for", on_change(&after))]);
    let text = refusal(chain, thread, "w3");
    assert!(
        text.contains("change 1 in notes is already closed"),
        "{text}"
    );
}

fn merged_by_forge(world: &World) {
    let merged = forge::Watched::Merged {
        repo: "notes".into(),
        n: 1,
        oid: "abc123".into(),
        by: Principal::Account(world.ada),
    };
    let announced = ::subscriptions_contract::Announced {
        addresses: vec![ducklink::path(forge::PROGRAM, &["notes", "change", "1"]).unwrap()],
        kind: "merged".into(),
        by: Some(world.ada),
        text: String::new(),
        settles: true,
        asks: false,
        closed: true,
        related: Vec::new(),
        event: abi::encode(&merged),
    };
    let by_forge = Origin::Program(forge::PROGRAM.into());
    let announce = ::subscriptions_contract::Op::Announce(announced);
    world
        .chain
        .submit(by_forge, ::subscriptions::PROGRAM, &announce)
        .unwrap();
}

#[test]
fn a_change_merged_ends_its_wait_once_forge_announces_it() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "watch my change", Some(WINDOW));
    seeded(&world, thread);
    let open = json!({ "repo": "notes", "from": "dev", "into": "main", "title": "dev's own" });
    turn(chain, 7, &[("o1", "forge_change_open", open)]);
    let source = head(chain, "notes", "dev");
    turn(chain, 9, &[("w1", "wait_for", on_change(&source))]);
    let wait = waited(chain, thread, "w1");
    chain.at(11, TIME_MS);
    assert!(wakes(chain, thread).is_empty());
    merged_by_forge(&world);
    let [wake] = wakes(chain, thread).try_into().expect("one wake");
    let words = format!(
        "harness wait-over wait={wait}\nchange 1 in notes was merged by account {} as abc123",
        world.ada
    );
    assert_eq!(wake, words);
}

#[test]
fn a_wait_until_merged_hears_no_push_and_ends_when_the_change_merges() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "wait for the merge", Some(WINDOW));
    seeded(&world, thread);
    let open = json!({ "repo": "notes", "from": "dev", "into": "main", "title": "dev's own" });
    turn(chain, 7, &[("o1", "forge_change_open", open)]);
    let until =
        |until: &str| json!({ "event": { "change": { "repo": "notes", "n": 1, "until": until } } });
    turn(
        chain,
        9,
        &[
            ("w1", "wait_for", until("merged")),
            ("w2", "wait_for", until("closed")),
        ],
    );
    let merged = waited(chain, thread, "w1");
    let closed = waited(chain, thread, "w2");

    chain.at(11, TIME_MS);
    world.mention("m2", "push twice");
    turn(
        chain,
        12,
        &[("c1", "forge_commit", commit("dev", "one.md"))],
    );
    turn(
        chain,
        14,
        &[("c2", "forge_commit", commit("dev", "two.md"))],
    );
    assert!(
        wakes(chain, thread).is_empty(),
        "a push wakes no wait until merged"
    );

    chain.at(16, TIME_MS);
    merged_by_forge(&world);
    chain.at(18, TIME_MS);
    let told = wakes(chain, thread);
    let ada = world.ada;
    let by_merge = format!(
        "harness wait-over wait={merged}\nchange 1 in notes was merged by account {ada} as abc123"
    );
    let not_closed = format!(
        "harness wait-over wait={closed}\nchange 1 in notes was merged by account {ada} as abc123, so it will not be closed"
    );
    assert!(
        told.iter().any(|wake| wake.starts_with(&by_merge)),
        "{told:?}"
    );
    assert!(
        told.iter().any(|wake| wake.starts_with(&not_closed)),
        "{told:?}"
    );
    assert_eq!(told.len(), 2, "each wait wakes once: {told:?}");
}

fn asked_and_left(world: &World, thread: u64) -> String {
    let chain = &world.chain;
    seeded(world, thread);
    let readme = |branch: &str| {
        json!({
            "repo": "notes",
            "branch": branch,
            "files": [{ "path": "README.md", "content": format!("# Notes\n{branch} line\n") }],
            "message": branch,
        })
    };
    turn(chain, 7, &[("c1", "forge_commit", readme("dev"))]);
    turn(chain, 9, &[("c2", "forge_commit", readme("main"))]);
    let open = json!({ "repo": "notes", "from": "dev", "into": "main", "title": "dev's own" });
    turn(chain, 11, &[("o1", "forge_change_open", open)]);
    let source = head(chain, "notes", "dev");
    let ask = json!({ "program": forge::PROGRAM, "op": { "merge_ask": {
        "repo": "notes",
        "n": 1,
        "expected_from": source,
    } } });
    turn(chain, 13, &[("a1", "network_call", ask)]);
    let answer = answered(chain, thread, "a1");
    let reason = answer["returned"]["left"]["reason"]
        .as_str()
        .unwrap_or_else(|| panic!("{answer}"));
    assert!(reason.contains("could not be built"), "{reason}");
    assert!(wakes(chain, thread).is_empty());
    reason.to_owned()
}

fn until_either() -> Value {
    json!({ "event": { "change": { "repo": "notes", "n": 1, "until": "either" } } })
}

#[test]
fn a_wait_armed_after_the_change_left_its_merge_line_wakes_at_once_saying_why() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "merge dev", Some(WINDOW));
    let reason = asked_and_left(&world, thread);
    turn(chain, 15, &[("w1", "wait_for", until_either())]);
    let wait = waited(chain, thread, "w1");
    let [wake] = wakes(chain, thread).try_into().expect("one wake");
    let words = format!(
        "harness wait-over wait={wait}\nchange 1 in notes left its merge line into main without landing: {reason}"
    );
    assert_eq!(wake, words);

    turn(chain, 17, &[("w2", "wait_for", until_either())]);
    waited(chain, thread, "w2");
    assert_eq!(
        wakes(chain, thread).len(),
        1,
        "told once, the next one waits"
    );
}

#[test]
fn a_leaving_one_conversation_was_told_of_wakes_another_of_the_agent_that_waits_after_it() {
    let world = world();
    let chain = &world.chain;
    let first = world.opened("m1", "merge dev", Some(WINDOW));
    let reason = asked_and_left(&world, first);
    turn(chain, 15, &[("w1", "wait_for", until_either())]);
    assert_eq!(wakes(chain, first).len(), 1);
    for (height, text) in [(17, "Waiting for it."), (18, "It left its line.")] {
        chain.at(height, TIME_MS);
        model_says(chain, json!([{ "type": "text", "text": text }]), "end_turn");
    }
    assert!(called(chain).is_empty(), "the first conversation is idle");

    let second = super::woken::bound(&world);
    turn(chain, 19, &[("w2", "wait_for", until_either())]);
    let wait = waited(chain, second, "w2");
    let [wake] = wakes(chain, second).try_into().expect("one wake");
    let words = format!(
        "harness wait-over wait={wait}\nchange 1 in notes left its merge line into main without landing: {reason}"
    );
    assert_eq!(wake, words);
    assert_eq!(wakes(chain, first).len(), 1, "the first is told once");
}
