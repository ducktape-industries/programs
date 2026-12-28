use crate::common;
use common::*;

const MAIN: &str = "refs/heads/main";
const FEATURE: &str = "refs/heads/feature";

fn seeded(store: &MemoryObjects, main: Oid, feature: Oid) -> MemorySandbox {
    let sandbox = founded();
    create(&sandbox, "project", HashKind::Sha1);
    let zero = Hash::Sha1.zero();
    let refs = [(zero, main, MAIN), (zero, feature, FEATURE)];
    let pack = pack_of(store, &all_ids(store));
    push(&sandbox, OWNER, "project", &refs, &pack).unwrap();
    sandbox
}

fn squash(heads: (Oid, Oid), message: Option<&str>, change: Option<u64>) -> Op {
    let (main, feature) = heads;
    Op::SquashMerge {
        repo: "project".into(),
        into: MAIN.as_bytes().to_vec(),
        from: forge::Revision::Ref(FEATURE.as_bytes().to_vec()),
        expected_into: main.to_hex(),
        expected_from: feature.to_hex(),
        message: message.map(Into::into),
        change,
    }
}

fn opened(sandbox: &MemorySandbox) -> u64 {
    let op = Op::ChangeOpen {
        repo: "project".into(),
        from: forge::Revision::Ref(FEATURE.as_bytes().to_vec()),
        into: MAIN.as_bytes().to_vec(),
        title: "Teach b".into(),
        body: "Why b changes.".into(),
        reviewers: Vec::new(),
    };
    match abi::decode(&act(sandbox, WRITER, &op).unwrap()).unwrap() {
        forge::OpReply::Change { n, .. } => n,
        other => panic!("{other:?}"),
    }
}

fn squashed(sandbox: &MemorySandbox, output: &[u8]) -> (Oid, Commit) {
    let forge::OpReply::Merged { oid, .. } = abi::decode(output).unwrap() else {
        panic!("a squash answers Merged");
    };
    let id = Oid::from_hex(Hash::Sha1, &oid).unwrap();
    let Oid::Sha1(digest) = id else {
        panic!("a sha1 repository");
    };
    let blob = sandbox.reads(1).blob_get(BlobId::Sha1(digest)).unwrap();
    (id, Commit::parse(&blob.body, Hash::Sha1).unwrap())
}

fn tree_with(store: &mut MemoryObjects, files: &[(&str, &[u8])]) -> Oid {
    let entries: Vec<(&str, Oid)> = files
        .iter()
        .map(|(name, content)| (*name, blob(store, content)))
        .collect();
    tree(store, &entries)
}

fn change_of(sandbox: &MemorySandbox, n: u64) -> forge::Change {
    let query = Query::Change {
        repo: "project".into(),
        n,
        page: PageRequest::first(8),
    };
    let reply: Reply = abi::decode(&ask(sandbox, &query).unwrap()).unwrap();
    let Reply::Change { change, .. } = reply else {
        panic!("{reply:?}");
    };
    change
}

fn diverged(store: &mut MemoryObjects) -> (Oid, Oid) {
    let root = file_commit(store, &[], 1, &[("a", b"1\n"), ("b", b"1\n")]);
    let first = file_commit(store, &[root], 2, &[("a", b"1\n"), ("b", b"2\n")]);
    let files: &[(&str, &[u8])] = &[("a", b"1\n"), ("b", b"2\n"), ("c", b"x\n")];
    let feature = file_commit(store, &[first], 3, files);
    let main = file_commit(store, &[root], 4, &[("a", b"2\n"), ("b", b"1\n")]);
    (main, feature)
}

fn landed() -> (MemorySandbox, MemoryObjects, u64, Oid, Commit) {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let (main, feature) = diverged(&mut store);
    let sandbox = seeded(&store, main, feature);
    let n = opened(&sandbox);
    let output = act(&sandbox, OWNER, &squash((main, feature), None, Some(n))).unwrap();
    let (id, commit) = squashed(&sandbox, &output);
    assert_eq!(commit.parents, [main]);
    (sandbox, store, n, id, commit)
}

#[test]
fn a_change_lands_as_one_squash_commit_on_the_target() {
    let (sandbox, mut store, n, id, commit) = landed();
    assert_eq!(refs_of(&sandbox, "project")[MAIN], id.to_hex());
    let files: &[(&str, &[u8])] = &[("a", b"2\n"), ("b", b"2\n"), ("c", b"x\n")];
    assert_eq!(commit.tree, tree_with(&mut store, files));
    let message = format!("Teach b (change {n})\n\nWhy b changes.\n");
    assert_eq!(commit.message, message.into_bytes());
    assert!(
        commit.author.email.starts_with(b"12@"),
        "{:?}",
        commit.author
    );
    assert!(
        commit.committer.email.starts_with(b"11@"),
        "{:?}",
        commit.committer
    );
    assert_eq!(commit.committer.time, (TIME / 1000) as i64);
    let change = change_of(&sandbox, n);
    assert_eq!(change.state, forge::ChangeState::Merged);
    assert_eq!(change.merge_oid, Some(id.to_hex()));
    assert_eq!(change.merged_by, Some(person(OWNER)));
}

#[test]
fn the_same_squash_makes_the_same_commit_id() {
    let (_, _, _, first, _) = landed();
    let (_, _, _, second, _) = landed();
    assert_eq!(first, second);
}

#[test]
fn a_branch_ahead_of_its_target_still_lands_as_one_commit() {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let root = file_commit(&mut store, &[], 1, &[("a", b"1\n")]);
    let first = file_commit(&mut store, &[root], 2, &[("a", b"1\n"), ("b", b"1\n")]);
    let feature = file_commit(&mut store, &[first], 3, &[("a", b"2\n"), ("b", b"1\n")]);
    let sandbox = seeded(&store, root, feature);
    let op = squash((root, feature), Some("Land it"), None);
    let (id, commit) = squashed(&sandbox, &act(&sandbox, OWNER, &op).unwrap());
    assert_eq!(refs_of(&sandbox, "project")[MAIN], id.to_hex());
    assert_eq!(commit.parents, [root]);
    let files: &[(&str, &[u8])] = &[("a", b"2\n"), ("b", b"1\n")];
    assert_eq!(commit.tree, tree_with(&mut store, files));
    assert_eq!(commit.message, b"Land it\n");
    assert_eq!(commit.author, commit.committer);
}

#[test]
fn a_file_both_sides_changed_merges_line_by_line() {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let root = file_commit(&mut store, &[], 1, &[("a", b"1\n2\n3\n4\n5\n")]);
    let feature = file_commit(&mut store, &[root], 2, &[("a", b"1\n2\n3\n4\nfive\n")]);
    let main = file_commit(&mut store, &[root], 3, &[("a", b"one\n2\n3\n4\n5\n")]);
    let sandbox = seeded(&store, main, feature);
    let op = squash((main, feature), Some("Five"), None);
    let (_, commit) = squashed(&sandbox, &act(&sandbox, OWNER, &op).unwrap());
    let files: &[(&str, &[u8])] = &[("a", b"one\n2\n3\n4\nfive\n")];
    assert_eq!(commit.tree, tree_with(&mut store, files));
}

#[test]
fn a_conflict_is_refused_and_writes_nothing() {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let root = file_commit(&mut store, &[], 1, &[("a", b"1\n"), ("b", b"1\n")]);
    let feature = file_commit(&mut store, &[root], 2, &[("a", b"3\n"), ("b", b"2\n")]);
    let main = file_commit(&mut store, &[root], 3, &[("a", b"2\n"), ("b", b"1\n")]);
    let sandbox = seeded(&store, main, feature);
    let n = opened(&sandbox);
    let blobs = sandbox.blob_count();
    let error = refused(&sandbox, OWNER, &squash((main, feature), None, Some(n)));
    assert_eq!(error.code, code::WRONG_STATE);
    let diagnostic: serde_json::Value =
        serde_json::from_str(error.message.lines().nth(1).unwrap()).unwrap();
    assert_eq!(
        diagnostic,
        serde_json::json!({ "conflicts": [{
        "path": "a", "kind": "both-changed",
        "base": { "start": 1, "count": 1, "text": "1\n" },
        "target": { "start": 1, "count": 1, "text": "2\n" },
        "change": { "start": 1, "count": 1, "text": "3\n" }
    }] })
    );
    assert_eq!(sandbox.blob_count(), blobs);
    assert_eq!(refs_of(&sandbox, "project")[MAIN], main.to_hex());
    assert_eq!(change_of(&sandbox, n).state, forge::ChangeState::Open);
}

#[test]
fn a_moved_head_is_stale() {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let (main, feature) = diverged(&mut store);
    let sandbox = seeded(&store, main, feature);
    let error = refused(
        &sandbox,
        OWNER,
        &squash((feature, feature), Some("x"), None),
    );
    assert_eq!(error.code, code::STALE);
    let named = format!(
        "{MAIN} is at {}, not expected_into {}",
        main.to_hex(),
        feature.to_hex()
    );
    assert!(error.message.contains(&named), "{}", error.message);
}

fn changed_head_refuses_both_merge_operations_without_writes(reference: &str) {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let (main, feature) = diverged(&mut store);
    let original = if reference == MAIN { main } else { feature };
    let moved = file_commit(&mut store, &[original], 5, &[("new", b"moved\n")]);
    let sandbox = seeded(&store, main, feature);
    let n = opened(&sandbox);
    push(
        &sandbox,
        OWNER,
        "project",
        &[(original, moved, reference)],
        &[],
    )
    .unwrap();
    let operations = [
        squash((main, feature), None, Some(n)),
        Op::Merge {
            repo: "project".into(),
            into: MAIN.as_bytes().to_vec(),
            from: forge::Revision::Ref(FEATURE.as_bytes().to_vec()),
            expected_into: main.to_hex(),
            expected_from: feature.to_hex(),
            result: feature.to_hex(),
            change: Some(n),
        },
    ];
    let refs = refs_of(&sandbox, "project");
    let change = change_of(&sandbox, n);
    let blobs = sandbox.blob_count();
    for operation in operations {
        let error = refused(&sandbox, OWNER, &operation);
        assert_eq!(error.code, code::STALE);
        assert_eq!(refs_of(&sandbox, "project"), refs);
        assert_eq!(change_of(&sandbox, n), change);
        assert_eq!(sandbox.blob_count(), blobs);
    }
}

#[test]
fn a_source_move_after_reading_inputs_refuses_merge_and_squash_atomically() {
    changed_head_refuses_both_merge_operations_without_writes(FEATURE);
}

#[test]
fn a_target_move_after_reading_inputs_refuses_merge_and_squash_atomically() {
    changed_head_refuses_both_merge_operations_without_writes(MAIN);
}

#[test]
fn a_target_the_repository_lacks_is_not_found_naming_it() {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let (main, feature) = diverged(&mut store);
    let sandbox = seeded(&store, main, feature);
    let op = Op::SquashMerge {
        repo: "project".into(),
        into: b"refs/heads/gone".to_vec(),
        from: forge::Revision::Ref(FEATURE.as_bytes().to_vec()),
        expected_into: main.to_hex(),
        expected_from: feature.to_hex(),
        message: Some("x".into()),
        change: None,
    };
    let error = refused(&sandbox, OWNER, &op);
    assert_eq!(error.code, code::NOT_FOUND);
    assert!(
        error
            .message
            .contains("repository project has no ref refs/heads/gone"),
        "{}",
        error.message
    );
}

#[test]
fn a_moved_source_is_stale_naming_where_it_is() {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let (main, feature) = diverged(&mut store);
    let sandbox = seeded(&store, main, feature);
    let error = refused(&sandbox, OWNER, &squash((main, main), Some("x"), None));
    assert_eq!(error.code, code::STALE);
    let named = format!(
        "the source is at {}, not expected_from {}",
        feature.to_hex(),
        main.to_hex()
    );
    assert!(error.message.contains(&named), "{}", error.message);
}

#[test]
fn a_missing_source_is_not_found_even_when_the_target_head_differs() {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let (main, feature) = diverged(&mut store);
    let sandbox = seeded(&store, main, feature);
    let from = forge::Revision::Ref(b"refs/heads/gone".to_vec());
    let ops = [
        Op::Merge {
            repo: "project".into(),
            into: MAIN.as_bytes().to_vec(),
            from: from.clone(),
            expected_into: feature.to_hex(),
            expected_from: feature.to_hex(),
            result: feature.to_hex(),
            change: None,
        },
        Op::SquashMerge {
            repo: "project".into(),
            into: MAIN.as_bytes().to_vec(),
            from,
            expected_into: feature.to_hex(),
            expected_from: feature.to_hex(),
            message: Some("x".into()),
            change: None,
        },
    ];
    for op in ops {
        let error = refused(&sandbox, OWNER, &op);
        assert_eq!(error.code, code::NOT_FOUND);
        assert!(
            error
                .message
                .contains("repository project has no ref refs/heads/gone"),
            "{}",
            error.message
        );
        assert_eq!(refs_of(&sandbox, "project")[MAIN], main.to_hex());
    }
}

#[test]
fn a_squash_without_a_change_needs_a_message() {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let (main, feature) = diverged(&mut store);
    let sandbox = seeded(&store, main, feature);
    let error = refused(&sandbox, OWNER, &squash((main, feature), None, None));
    assert_eq!(error.code, code::INVALID_INPUT);
}

#[test]
fn unrelated_histories_are_refused() {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let main = file_commit(&mut store, &[], 1, &[("a", b"1\n")]);
    let feature = file_commit(&mut store, &[], 2, &[("b", b"1\n")]);
    let sandbox = seeded(&store, main, feature);
    let error = refused(&sandbox, OWNER, &squash((main, feature), Some("x"), None));
    assert_eq!(error.code, code::WRONG_STATE);
}

fn stacked(store: &mut MemoryObjects, main_a: &[u8]) -> (Oid, Oid) {
    let root = file_commit(store, &[], 1, &[("a", b"1\n2\n3\n")]);
    let lower = file_commit(store, &[root], 2, &[("a", b"1\nlow\n3\n")]);
    let upper = file_commit(store, &[lower], 3, &[("a", b"1\nlow up\n3\n")]);
    let squashed = file_commit(store, &[root], 4, &[("a", b"1\nlow\n3\n")]);
    let main = file_commit(store, &[squashed], 5, &[("a", main_a), ("b", b"1\n")]);
    (main, upper)
}

#[test]
fn a_change_stacked_on_a_squashed_change_lands_with_only_its_own_edits() {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let (main, upper) = stacked(&mut store, b"1\nlow\n3\n");
    let sandbox = seeded(&store, main, upper);
    let n = opened(&sandbox);
    let output = act(&sandbox, OWNER, &squash((main, upper), None, Some(n))).unwrap();
    let (_, commit) = squashed(&sandbox, &output);
    assert_eq!(commit.parents, [main]);
    let files: &[(&str, &[u8])] = &[("a", b"1\nlow up\n3\n"), ("b", b"1\n")];
    assert_eq!(commit.tree, tree_with(&mut store, files));
}

#[test]
fn a_stacked_change_still_conflicts_with_a_divergent_edit_on_the_target() {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let (main, upper) = stacked(&mut store, b"1\nlow main\n3\n");
    let sandbox = seeded(&store, main, upper);
    let error = refused(&sandbox, OWNER, &squash((main, upper), Some("x"), None));
    assert_eq!(error.code, code::WRONG_STATE);
    let diagnostic: serde_json::Value =
        serde_json::from_str(error.message.lines().nth(1).unwrap()).unwrap();
    assert_eq!(
        diagnostic,
        serde_json::json!({ "conflicts": [{
        "path": "a", "kind": "both-changed",
        "base": { "start": 2, "count": 1, "text": "low\n" },
        "target": { "start": 2, "count": 1, "text": "low main\n" },
        "change": { "start": 2, "count": 1, "text": "low up\n" }
    }] })
    );
}

const LOWER: &str = "refs/heads/lower";
const LOW: &[u8] = b"1\nlow\n3\n";
const LOW_UP: &[u8] = b"1\nlow up\n3\n";

struct Stack {
    store: MemoryObjects,
    main: Oid,
    lower: Oid,
}

fn under_another() -> Stack {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let root = file_commit(&mut store, &[], 1, &[("a", b"1\n2\n3\n")]);
    let lower = file_commit(&mut store, &[root], 2, &[("a", LOW), ("c", b"c\n")]);
    let moved: &[(&str, &[u8])] = &[("a", b"1\n2\n3\n"), ("b", b"main\n")];
    let main = file_commit(&mut store, &[root], 3, moved);
    Stack { store, main, lower }
}

fn land_lower(stack: &Stack, upper: Oid) -> (MemorySandbox, Oid) {
    let sandbox = seeded(&stack.store, stack.main, upper);
    let to_lower = [(Hash::Sha1.zero(), stack.lower, LOWER)];
    push(&sandbox, OWNER, "project", &to_lower, b"").unwrap();
    let mut op = squash((stack.main, stack.lower), Some("Lower"), None);
    let Op::SquashMerge { from, .. } = &mut op else {
        panic!("a squash");
    };
    *from = forge::Revision::Ref(LOWER.as_bytes().to_vec());
    let (landed, _) = squashed(&sandbox, &act(&sandbox, OWNER, &op).unwrap());
    (sandbox, landed)
}

#[test]
fn a_change_on_one_that_landed_brings_only_its_own_edits_wherever_the_target_was() {
    for took_main_in in [false, true] {
        let mut stack = under_another();
        let own: &[(&str, &[u8])] = &[("a", LOW_UP), ("c", b"c\n")];
        let with_main: &[(&str, &[u8])] = &[("a", LOW_UP), ("b", b"main\n"), ("c", b"c\n")];
        let (parents, files) = match took_main_in {
            false => (vec![stack.lower], own),
            true => (vec![stack.lower, stack.main], with_main),
        };
        let upper = file_commit(&mut stack.store, &parents, 4, files);
        let (sandbox, landed) = land_lower(&stack, upper);
        let op = squash((landed, upper), Some("Upper"), None);
        let (_, commit) = squashed(&sandbox, &act(&sandbox, OWNER, &op).unwrap());
        assert_eq!(commit.parents, [landed]);
        assert_eq!(commit.tree, tree_with(&mut stack.store, with_main));
    }
}

#[test]
fn what_the_target_undid_of_a_landed_change_stays_undone() {
    let mut stack = under_another();
    let files: &[(&str, &[u8])] = &[("a", LOW), ("c", b"c\n"), ("d", b"d\n")];
    let upper = file_commit(&mut stack.store, &[stack.lower], 4, files);
    let (sandbox, landed) = land_lower(&stack, upper);
    let without_c: &[(&str, &[u8])] = &[("a", LOW), ("b", b"main\n")];
    let undone = file_commit(&mut stack.store, &[landed], 5, without_c);
    let pack = pack_of(&stack.store, &all_ids(&stack.store));
    push(&sandbox, OWNER, "project", &[(landed, undone, MAIN)], &pack).unwrap();

    let again = Op::SquashMerge {
        repo: "project".into(),
        into: MAIN.as_bytes().to_vec(),
        from: forge::Revision::Ref(LOWER.as_bytes().to_vec()),
        expected_into: undone.to_hex(),
        expected_from: stack.lower.to_hex(),
        message: Some("Lower".into()),
        change: None,
    };
    let error = refused(&sandbox, OWNER, &again);
    assert_eq!(error.code, code::WRONG_STATE);
    assert!(error.message.contains("undo the undoing"), "{error:?}");

    let op = squash((undone, upper), Some("Upper"), None);
    let (_, commit) = squashed(&sandbox, &act(&sandbox, OWNER, &op).unwrap());
    let files: &[(&str, &[u8])] = &[("a", LOW), ("b", b"main\n"), ("d", b"d\n")];
    assert_eq!(commit.tree, tree_with(&mut stack.store, files));
}
