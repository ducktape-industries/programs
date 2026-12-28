//! A change brings only its own edits onto what a squash or a rebase was made from, the same whether
//! forge has let go of the branches in between or not.

mod common;
use common::*;
use forge::Revision;

const MAIN: &str = "refs/heads/main";
const LOWER: &str = "refs/heads/lower";
const UPPER: &str = "refs/heads/upper";
const RELEASE: &str = "refs/heads/release";
const BESIDE: &str = "refs/heads/beside";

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
    let sandbox = founded();
    create(&sandbox, "project", HashKind::Sha1);
    sandbox.open_to_anyone(OWNER, "project").unwrap();
    let zero = Hash::Sha1.zero();
    let refs: Vec<(Oid, Oid, &str)> = (branches.iter())
        .map(|(name, at)| (zero, *at, *name))
        .collect();
    let pack = pack_of(store, &all_ids(store));
    push(&sandbox, OWNER, "project", &refs, &pack).unwrap();
    come_to_rest(&sandbox);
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
    come_to_rest(sandbox);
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
    come_to_rest(sandbox);
    let close = Op::ChangeClose {
        repo: "project".into(),
        n,
    };
    act(sandbox, OWNER, &close).unwrap();
}

fn head(sandbox: &MemorySandbox, branch: &str) -> Oid {
    Oid::from_hex(Hash::Sha1, at(sandbox, branch).as_bytes()).unwrap()
}

fn goes_on(
    sandbox: &MemorySandbox,
    store: &mut MemoryObjects,
    branch: &str,
    takes_in: &[Oid],
    files: Files,
) {
    let stood = head(sandbox, branch);
    let next = file_commit(store, &[&[stood][..], takes_in].concat(), 6, files);
    let mut brought = all_ids(store);
    brought.retain(|id| !holds(sandbox, *id));
    let pack = pack_of(store, &brought);
    push(sandbox, OWNER, "project", &[(stood, next, branch)], &pack).unwrap();
}

fn tree_at(sandbox: &MemorySandbox, branch: &str) -> Oid {
    let head = head(sandbox, branch);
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
    for lets_go in [false, true] {
        let mut stack = stacked();
        let more: Files = &[("a", LOW), ("c", b"later\n")];
        let later = file_commit(&mut stack.store, &[stack.lower], 5, more);
        let branches = [(MAIN, stack.main), (LOWER, later), (UPPER, stack.upper)];
        let sandbox = founded_with(&stack.store, &branches);
        land(&sandbox, LOWER, MAIN);
        delete(&sandbox, LOWER);
        if lets_go {
            come_to_rest(&sandbox);
        }
        assert_eq!(holds(&sandbox, later), !lets_go);
        land(&sandbox, UPPER, MAIN);
        let files: Files = &[("a", LOW_UP), ("b", b"main\n"), ("c", b"later\n")];
        assert_eq!(tree_at(&sandbox, MAIN), tree_with(&mut stack.store, files));
    }
}

#[test]
fn a_change_on_one_that_was_rebased_and_landed_brings_only_its_own_edits() {
    for lets_go in [false, true] {
        let mut stack = stacked();
        let branches = [
            (MAIN, stack.main),
            (LOWER, stack.lower),
            (UPPER, stack.upper),
        ];
        let sandbox = founded_with(&stack.store, &branches);
        rebase(&sandbox, LOWER);
        land(&sandbox, LOWER, MAIN);
        delete(&sandbox, LOWER);
        if lets_go {
            come_to_rest(&sandbox);
        }
        land(&sandbox, UPPER, MAIN);
        let files: Files = &[("a", LOW_UP), ("b", b"main\n")];
        assert_eq!(tree_at(&sandbox, MAIN), tree_with(&mut stack.store, files));
    }
}

#[test]
fn a_change_rebased_before_the_one_under_it_landed_brings_only_its_own_edits() {
    for lets_go in [false, true] {
        let mut stack = stacked();
        let branches = [
            (MAIN, stack.main),
            (LOWER, stack.lower),
            (UPPER, stack.upper),
        ];
        let sandbox = founded_with(&stack.store, &branches);
        rebase(&sandbox, UPPER);
        land(&sandbox, LOWER, MAIN);
        delete(&sandbox, LOWER);
        if lets_go {
            come_to_rest(&sandbox);
        }
        assert!(holds(&sandbox, stack.lower), "what was rebased names it");
        land(&sandbox, UPPER, MAIN);
        delete(&sandbox, UPPER);
        let files: Files = &[("a", LOW_UP), ("b", b"main\n")];
        assert_eq!(tree_at(&sandbox, MAIN), tree_with(&mut stack.store, files));
        come_to_rest(&sandbox);
        assert!(!holds(&sandbox, stack.lower));
    }
}

#[test]
fn a_commit_two_squashes_alone_name_counts_for_nothing_before_it_goes_too() {
    let refusals = [false, true].map(|lets_go| {
        let mut stack = stacked();
        let ahead: Files = &[("a", b"1\n2\n3\n"), ("b", b"main\n"), ("r", b"r\n")];
        let release = file_commit(&mut stack.store, &[stack.main], 5, ahead);
        let branches = [(MAIN, stack.main), (RELEASE, release), (LOWER, stack.lower)];
        let sandbox = founded_with(&stack.store, &branches);
        land(&sandbox, LOWER, RELEASE);
        land(&sandbox, LOWER, MAIN);
        let edited: Files = &[("a", b"1\nlow main\n3\n"), ("b", b"main\n")];
        goes_on(&sandbox, &mut stack.store, MAIN, &[], edited);
        delete(&sandbox, LOWER);
        if lets_go {
            come_to_rest(&sandbox);
        }
        assert_eq!(holds(&sandbox, stack.lower), !lets_go);
        refused(&sandbox, OWNER, &landing(&sandbox, RELEASE, MAIN)).message
    });
    assert!(refusals[0].contains("both-changed"), "{refusals:?}");
    assert_eq!(refusals[0], refusals[1]);
}

fn on_one_and_on_main_as_it_was(lower_at: i64) -> Stack {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let root = file_commit(&mut store, &[], 1, &[("a", b"1\n")]);
    let main = file_commit(&mut store, &[root], 2, &[("a", b"2\n")]);
    let own: Files = &[("a", b"1\n"), ("low", b"low\n")];
    let lower = file_commit(&mut store, &[root], lower_at, own);
    let both: Files = &[("a", b"2\n"), ("low", b"low\n")];
    let upper = file_commit(&mut store, &[lower, main], lower_at + 1, both);
    Stack {
        store,
        main,
        lower,
        upper,
    }
}

#[test]
fn a_change_that_took_main_in_twice_lands_after_one_made_from_it_landed() {
    let lower_has_the_lower_id = |stack: &Stack| stack.lower < stack.main;
    let mut stacks = (3..).map(on_one_and_on_main_as_it_was);
    let mut stack = stacks.find(lower_has_the_lower_id).unwrap();
    let beside: Files = &[("a", b"2\n"), ("beside", b"\n"), ("low", b"low\n")];
    let beside = file_commit(&mut stack.store, &[stack.upper], 5, beside);
    let branches = [
        (MAIN, stack.main),
        (LOWER, stack.lower),
        (UPPER, stack.upper),
        (BESIDE, beside),
    ];
    let sandbox = founded_with(&stack.store, &branches);
    land(&sandbox, LOWER, MAIN);
    let edited: Files = &[("a", b"3\n"), ("low", b"low\n")];
    goes_on(&sandbox, &mut stack.store, MAIN, &[], edited);
    let took_main_in: Files = &[("a", b"3\n"), ("low", b"low\n"), ("up", b"up\n")];
    let main = head(&sandbox, MAIN);
    goes_on(&sandbox, &mut stack.store, UPPER, &[main], took_main_in);
    land(&sandbox, BESIDE, MAIN);
    let edited: Files = &[("a", b"4\n"), ("beside", b"\n"), ("low", b"low\n")];
    goes_on(&sandbox, &mut stack.store, MAIN, &[], edited);
    land(&sandbox, UPPER, MAIN);
    let files: Files = &[
        ("a", b"4\n"),
        ("beside", b"\n"),
        ("low", b"low\n"),
        ("up", b"up\n"),
    ];
    assert_eq!(tree_at(&sandbox, MAIN), tree_with(&mut stack.store, files));
}
