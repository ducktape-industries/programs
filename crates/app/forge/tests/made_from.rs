//! A change brings only its own edits onto what a squash or a rebase was made from, the same whether a
//! collection ran in between or not.

mod common;
use common::node::{collected, holds, placed};
use common::*;
use forge::Revision;

const MAIN: &str = "refs/heads/main";
const LOWER: &str = "refs/heads/lower";
const UPPER: &str = "refs/heads/upper";
const RELEASE: &str = "refs/heads/release";

const LOW: &[u8] = b"1\nlow\n3\n";
const LOW_UP: &[u8] = b"1\nlow up\n3\n";

type Files<'a> = &'a [(&'a str, &'a [u8])];

struct Stack {
    store: MemoryObjects,
    main: Oid,
    lower: Oid,
    upper: Oid,
}

fn stacked() -> Stack {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let root = file_commit(&mut store, &[], 1, &[("a", b"1\n2\n3\n")]);
    let lower = file_commit(&mut store, &[root], 2, &[("a", LOW)]);
    let upper = file_commit(&mut store, &[lower], 3, &[("a", LOW_UP)]);
    let moved: Files = &[("a", b"1\n2\n3\n"), ("b", b"main\n")];
    let main = file_commit(&mut store, &[root], 4, moved);
    Stack {
        store,
        main,
        lower,
        upper,
    }
}

fn founded_with(store: &MemoryObjects, branches: &[(&str, Oid)]) -> MemorySandbox {
    let mut sandbox = founded();
    placed(&mut sandbox);
    create(&sandbox, "project", HashKind::Sha1);
    sandbox.open_to_anyone(OWNER, "project").unwrap();
    let zero = Hash::Sha1.zero();
    let refs: Vec<(Oid, Oid, &str)> = (branches.iter())
        .map(|(name, at)| (zero, *at, *name))
        .collect();
    let pack = pack_of(store, &all_ids(store));
    push(&sandbox, OWNER, "project", &refs, &pack).unwrap();
    give_places(&sandbox);
    sandbox
}

fn at(sandbox: &MemorySandbox, branch: &str) -> String {
    refs_of(sandbox, "project")[branch].clone()
}

fn landing(sandbox: &MemorySandbox, from: &str, into: &str) -> Op {
    Op::SquashMerge {
        repo: "project".into(),
        into: into.as_bytes().to_vec(),
        from: Revision::Ref(from.as_bytes().to_vec()),
        expected_into: at(sandbox, into),
        expected_from: at(sandbox, from),
        message: Some(format!("Land {from}")),
        change: None,
    }
}

fn land(sandbox: &MemorySandbox, from: &str, into: &str) {
    act(sandbox, OWNER, &landing(sandbox, from, into)).unwrap();
    give_places(sandbox);
}

fn delete(sandbox: &MemorySandbox, branch: &str) {
    let op = Op::DeleteBranch {
        repo: "project".into(),
        branch: branch.as_bytes().to_vec(),
        expected: at(sandbox, branch),
    };
    act(sandbox, OWNER, &op).unwrap();
}

fn rebase(sandbox: &MemorySandbox, branch: &str) {
    let open = Op::ChangeOpen {
        repo: "project".into(),
        from: Revision::Ref(branch.as_bytes().to_vec()),
        into: MAIN.as_bytes().to_vec(),
        title: format!("Rebase {branch}"),
        body: String::new(),
        reviewers: Vec::new(),
    };
    let n = match abi::decode(&act(sandbox, OWNER, &open).unwrap()).unwrap() {
        forge::OpReply::Change { n, .. } => n,
        other => panic!("{other:?}"),
    };
    let rebase = Op::Rebase {
        repo: "project".into(),
        n,
        onto: Revision::Ref(MAIN.as_bytes().to_vec()),
        expected_head: at(sandbox, branch),
    };
    act(sandbox, OWNER, &rebase).unwrap();
    give_places(sandbox);
    let close = Op::ChangeClose {
        repo: "project".into(),
        n,
    };
    act(sandbox, OWNER, &close).unwrap();
}

fn tree_at(sandbox: &MemorySandbox, branch: &str) -> Oid {
    let head = Oid::from_hex(Hash::Sha1, at(sandbox, branch).as_bytes()).unwrap();
    let blob = sandbox.reads(1).blob_get(forge::blob_id_of(&head)).unwrap();
    Commit::parse(&blob.body, Hash::Sha1).unwrap().tree
}

fn tree_with(store: &mut MemoryObjects, files: Files) -> Oid {
    let entries: Vec<(&str, Oid)> = (files.iter())
        .map(|(name, content)| (*name, blob(store, content)))
        .collect();
    tree(store, &entries)
}

#[test]
fn a_change_on_an_earlier_commit_of_one_that_landed_brings_only_its_own_edits() {
    for collects in [false, true] {
        let mut stack = stacked();
        let more: Files = &[("a", LOW), ("c", b"later\n")];
        let later = file_commit(&mut stack.store, &[stack.lower], 5, more);
        let branches = [(MAIN, stack.main), (LOWER, later), (UPPER, stack.upper)];
        let mut sandbox = founded_with(&stack.store, &branches);
        land(&sandbox, LOWER, MAIN);
        delete(&sandbox, LOWER);
        if collects {
            collected(&mut sandbox, 1);
            assert!(!holds(&sandbox, later));
        }
        land(&sandbox, UPPER, MAIN);
        let files: Files = &[("a", LOW_UP), ("b", b"main\n"), ("c", b"later\n")];
        assert_eq!(tree_at(&sandbox, MAIN), tree_with(&mut stack.store, files));
    }
}

#[test]
fn a_change_on_one_that_was_rebased_and_landed_brings_only_its_own_edits() {
    for collects in [false, true] {
        let mut stack = stacked();
        let branches = [
            (MAIN, stack.main),
            (LOWER, stack.lower),
            (UPPER, stack.upper),
        ];
        let mut sandbox = founded_with(&stack.store, &branches);
        rebase(&sandbox, LOWER);
        land(&sandbox, LOWER, MAIN);
        delete(&sandbox, LOWER);
        if collects {
            collected(&mut sandbox, 1);
        }
        land(&sandbox, UPPER, MAIN);
        let files: Files = &[("a", LOW_UP), ("b", b"main\n")];
        assert_eq!(tree_at(&sandbox, MAIN), tree_with(&mut stack.store, files));
    }
}

#[test]
fn a_change_rebased_before_the_one_under_it_landed_brings_only_its_own_edits() {
    for collects in [false, true] {
        let mut stack = stacked();
        let branches = [
            (MAIN, stack.main),
            (LOWER, stack.lower),
            (UPPER, stack.upper),
        ];
        let mut sandbox = founded_with(&stack.store, &branches);
        rebase(&sandbox, UPPER);
        land(&sandbox, LOWER, MAIN);
        delete(&sandbox, LOWER);
        if collects {
            collected(&mut sandbox, 1);
            assert!(holds(&sandbox, stack.lower));
        }
        land(&sandbox, UPPER, MAIN);
        delete(&sandbox, UPPER);
        let files: Files = &[("a", LOW_UP), ("b", b"main\n")];
        assert_eq!(tree_at(&sandbox, MAIN), tree_with(&mut stack.store, files));
        if collects {
            collected(&mut sandbox, 1);
            assert!(!holds(&sandbox, stack.lower));
        }
    }
}

#[test]
fn a_commit_two_squashes_alone_name_counts_for_nothing_before_it_is_collected_too() {
    let refusals = [false, true].map(|collects| {
        let mut stack = stacked();
        let ahead: Files = &[("a", b"1\n2\n3\n"), ("b", b"main\n"), ("r", b"r\n")];
        let release = file_commit(&mut stack.store, &[stack.main], 5, ahead);
        let branches = [(MAIN, stack.main), (RELEASE, release), (LOWER, stack.lower)];
        let mut sandbox = founded_with(&stack.store, &branches);
        land(&sandbox, LOWER, RELEASE);
        land(&sandbox, LOWER, MAIN);
        let landed = Oid::from_hex(Hash::Sha1, at(&sandbox, MAIN).as_bytes()).unwrap();
        let edited: Files = &[("a", b"1\nlow main\n3\n"), ("b", b"main\n")];
        let edited = file_commit(&mut stack.store, &[landed], 6, edited);
        let pack = pack_of(&stack.store, &all_ids(&stack.store));
        push(&sandbox, OWNER, "project", &[(landed, edited, MAIN)], &pack).unwrap();
        delete(&sandbox, LOWER);
        if collects {
            collected(&mut sandbox, 1);
            assert!(!holds(&sandbox, stack.lower));
        }
        refused(&sandbox, OWNER, &landing(&sandbox, RELEASE, MAIN)).message
    });
    assert!(refusals[0].contains("both-changed"), "{refusals:?}");
    assert_eq!(refusals[0], refusals[1]);
}
