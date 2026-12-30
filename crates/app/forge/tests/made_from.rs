//! A change brings only its own edits onto what a squash or a rebase was made from, the same whether
//! forge has let go of the branches in between or not, and all of them where another branch took it in
//! before it landed, also where an older build wrote down that the target had it.

use crate::common;
use common::*;
use forge::Revision;
use forge::tables::{BROUGHT_BY, LANDED_IN, MADE_FROM, PLACED_BY_TREE, SPINES, TAKEN_IN_BY};

const MAIN: &str = "refs/heads/main";
const LOWER: &str = "refs/heads/lower";
const UPPER: &str = "refs/heads/upper";
const RELEASE: &str = "refs/heads/release";
const BESIDE: &str = "refs/heads/beside";
const WAITS: &str = "refs/heads/waits";
const OTHER: &str = "refs/heads/other";
const OLD: &str = "refs/heads/old";

const AS_IT_WAS: &[u8] = b"1\n2\n3\n";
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

fn forward(sandbox: &MemorySandbox, into: &str, to: &str, change: Option<u64>) {
    let op = Op::Merge {
        repo: "project".into(),
        into: into.as_bytes().to_vec(),
        from: Revision::Ref(to.as_bytes().to_vec()),
        expected_into: at(sandbox, into),
        expected_from: at(sandbox, to),
        result: at(sandbox, to),
        change,
    };
    act(sandbox, OWNER, &op).unwrap();
}

fn delete(sandbox: &MemorySandbox, branch: &str) {
    let op = Op::DeleteBranch {
        repo: "project".into(),
        branch: branch.as_bytes().to_vec(),
        expected: at(sandbox, branch),
    };
    act(sandbox, OWNER, &op).unwrap();
}

fn open(sandbox: &MemorySandbox, branch: &str) -> u64 {
    let open = Op::ChangeOpen {
        repo: "project".into(),
        from: Revision::Ref(branch.as_bytes().to_vec()),
        into: MAIN.as_bytes().to_vec(),
        title: format!("Change {branch}"),
        body: String::new(),
        reviewers: Vec::new(),
    };
    match abi::decode(&act(sandbox, OWNER, &open).unwrap()).unwrap() {
        forge::OpReply::Change { n, .. } => n,
        other => panic!("{other:?}"),
    }
}

fn landing_of(sandbox: &MemorySandbox, n: u64, branch: &str) -> Op {
    let mut op = landing(sandbox, branch, MAIN);
    if let Op::SquashMerge {
        message, change, ..
    } = &mut op
    {
        *message = None;
        *change = Some(n);
    }
    op
}

fn land_change(sandbox: &MemorySandbox, n: u64, branch: &str) {
    act(sandbox, OWNER, &landing_of(sandbox, n, branch)).unwrap();
    come_to_rest(sandbox);
}

fn staged_before_it_left(sandbox: &MemorySandbox, n: u64, branch: &str) -> Oid {
    let require = |required| Op::RequireStatus {
        repo: "project".into(),
        context: "tests".into(),
        reporter: person(OWNER),
        required,
    };
    act(sandbox, OWNER, &require(true)).unwrap();
    let merge_ask = Op::MergeAsk {
        repo: "project".into(),
        n,
        expected_from: at(sandbox, branch),
    };
    act(sandbox, OWNER, &merge_ask).unwrap();
    let line = Query::MergeLine {
        repo: "project".into(),
        into: MAIN.as_bytes().to_vec(),
        page: PageRequest::default(),
    };
    let Reply::MergeLine { staged, .. } = abi::decode(&ask(sandbox, &line).unwrap()).unwrap()
    else {
        panic!("MergeLine answers MergeLine");
    };
    let leave = Op::MergeLeave {
        repo: "project".into(),
        n,
    };
    act(sandbox, OWNER, &leave).unwrap();
    act(sandbox, OWNER, &require(false)).unwrap();
    let squash = staged.expect("the only change in the line is staged");
    Oid::from_hex(Hash::Sha1, squash.commit.as_bytes()).unwrap()
}

fn rebase_change(sandbox: &MemorySandbox, n: u64, branch: &str) {
    let rebase = Op::Rebase {
        repo: "project".into(),
        n,
        onto: Revision::Ref(MAIN.as_bytes().to_vec()),
        expected_head: at(sandbox, branch),
    };
    act(sandbox, OWNER, &rebase).unwrap();
    come_to_rest(sandbox);
}

fn rebase(sandbox: &MemorySandbox, branch: &str) {
    let n = open(sandbox, branch);
    rebase_change(sandbox, n, branch);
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
    for (lands_itself, lets_go) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut stack = stacked();
        let branches = [
            (MAIN, stack.main),
            (LOWER, stack.lower),
            (UPPER, stack.upper),
        ];
        let sandbox = founded_with(&stack.store, &branches);
        rebase(&sandbox, LOWER);
        match lands_itself {
            true => forward(&sandbox, MAIN, LOWER, None),
            false => land(&sandbox, LOWER, MAIN),
        }
        delete(&sandbox, LOWER);
        if lets_go {
            come_to_rest(&sandbox);
        }
        land(&sandbox, UPPER, MAIN);
        let files: Files = &[("a", LOW_UP), ("b", b"main\n")];
        assert_eq!(tree_at(&sandbox, MAIN), tree_with(&mut stack.store, files));
        delete(&sandbox, UPPER);
        come_to_rest(&sandbox);
        assert!(
            !holds(&sandbox, stack.lower),
            "what landed keeps no old head"
        );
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

#[derive(Clone, Copy, Debug)]
enum Taken {
    AsTheLineStagedIt,
    AtItsHead,
    AtItsHeadThenRebased,
    AtItsHeadThenRebasedAndForwardedTo,
    AtItsHeadThenRebasedAndGoneOnFrom,
    AsItsStart,
}

const EVERY_WAY: [Taken; 6] = [
    Taken::AsTheLineStagedIt,
    Taken::AtItsHead,
    Taken::AtItsHeadThenRebased,
    Taken::AtItsHeadThenRebasedAndForwardedTo,
    Taken::AtItsHeadThenRebasedAndGoneOnFrom,
    Taken::AsItsStart,
];

const WITHOUT_IT: Files = &[("a", AS_IT_WAS), ("b", b"main\n"), ("z", b"other\n")];
const WITH_IT: Files = &[
    ("a", LOW),
    ("b", b"main\n"),
    ("c", b"waits\n"),
    ("z", b"other\n"),
];

/// What takes the change that waits in: a branch nobody opened, or a change of its own.
#[derive(Clone, Copy, Debug)]
enum Taker {
    ABranch,
    AChange,
}

struct Waits {
    store: MemoryObjects,
    sandbox: MemorySandbox,
    n: u64,
    /// The commits of the change that waits which the other took in.
    taken_in: Vec<Oid>,
    /// Where the other stood before it landed or was rebased.
    stood: Oid,
}

fn waits_while_another_takes_it_in_and_lands(
    taker: Taker,
    taken: Taken,
    landed_with: Files,
) -> Waits {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let root = file_commit(&mut store, &[], 1, &[("a", AS_IT_WAS)]);
    let moved: Files = &[("a", AS_IT_WAS), ("b", b"main\n")];
    let main = file_commit(&mut store, &[root], 2, moved);
    let own: Files = &[("a", LOW), ("c", b"waits\n")];
    let waits = file_commit(&mut store, &[root], 3, own);
    let beside = file_commit(&mut store, &[root], 4, WITHOUT_IT);
    let other = match taken {
        Taken::AsItsStart => waits,
        _ => beside,
    };
    let sandbox = founded_with(&store, &[(MAIN, main), (WAITS, waits), (OTHER, other)]);
    let n = open(&sandbox, WAITS);
    let taken_in = match taken {
        Taken::AsTheLineStagedIt => vec![waits, staged_before_it_left(&sandbox, n, WAITS)],
        _ => vec![waits],
    };
    let other = match taker {
        Taker::ABranch => None,
        Taker::AChange => Some(open(&sandbox, OTHER)),
    };
    let takes_in = match taken {
        Taken::AsItsStart => None,
        _ => taken_in.last(),
    };
    if let Some(takes_in) = takes_in {
        goes_on(&sandbox, &mut store, OTHER, &[*takes_in], WITH_IT);
    }
    goes_on(&sandbox, &mut store, OTHER, &[], landed_with);
    let stood = head(&sandbox, OTHER);
    if other.is_some() {
        let keeps_it = [(Hash::Sha1.zero(), stood, OLD)];
        push(&sandbox, OWNER, "project", &keeps_it, &[]).unwrap();
    }
    let rebase = || match other {
        Some(n) => rebase_change(&sandbox, n, OTHER),
        None => rebase(&sandbox, OTHER),
    };
    let land = || match other {
        Some(n) => land_change(&sandbox, n, OTHER),
        None => land(&sandbox, OTHER, MAIN),
    };
    match taken {
        Taken::AsTheLineStagedIt | Taken::AtItsHead | Taken::AsItsStart => land(),
        Taken::AtItsHeadThenRebased => {
            rebase();
            land();
        }
        Taken::AtItsHeadThenRebasedAndForwardedTo => {
            rebase();
            forward(&sandbox, MAIN, OTHER, other);
        }
        Taken::AtItsHeadThenRebasedAndGoneOnFrom => {
            rebase();
            goes_on(&sandbox, &mut store, OTHER, &[], landed_with);
            forward(&sandbox, MAIN, OTHER, other);
        }
    }
    come_to_rest(&sandbox);
    assert_eq!(
        tree_at(&sandbox, MAIN),
        tree_with(&mut store, landed_with),
        "{taker:?}, {taken:?}"
    );
    if other.is_none() {
        delete(&sandbox, OTHER);
    }
    Waits {
        store,
        sandbox,
        n,
        taken_in,
        stood,
    }
}

#[test]
fn a_change_another_branch_took_in_before_it_landed_lands_whole() {
    let every_way = EVERY_WAY.into_iter();
    let by_each = every_way.flat_map(|taken| [(Taker::ABranch, taken), (Taker::AChange, taken)]);
    for (taker, taken) in by_each {
        for landed_with in [WITHOUT_IT, WITH_IT] {
            for goes_on_first in [false, true] {
                let waits = waits_while_another_takes_it_in_and_lands(taker, taken, landed_with);
                let (mut store, sandbox) = (waits.store, waits.sandbox);
                let mut whole = WITH_IT.to_vec();
                if goes_on_first {
                    let later: Files = &[("a", LOW), ("c", b"waits\n"), ("d", b"later\n")];
                    goes_on(&sandbox, &mut store, WAITS, &[], later);
                    whole.insert(3, ("d", b"later\n"));
                }
                land_change(&sandbox, waits.n, WAITS);
                assert_eq!(
                    tree_at(&sandbox, MAIN),
                    tree_with(&mut store, &whole),
                    "{taker:?}, {taken:?}, {goes_on_first}"
                );
            }
        }
    }
}

#[test]
fn a_change_whose_lines_the_branch_that_took_it_in_changed_is_refused_by_them() {
    let changed: Files = &[
        ("a", LOW_UP),
        ("b", b"main\n"),
        ("c", b"waits\n"),
        ("z", b"other\n"),
    ];
    for taken in EVERY_WAY {
        let Waits { sandbox, n, .. } =
            waits_while_another_takes_it_in_and_lands(Taker::ABranch, taken, changed);
        let why = refused(&sandbox, OWNER, &landing_of(&sandbox, n, WAITS)).message;
        assert!(why.contains("both-changed"), "{taken:?}: {why}");
    }
}

#[test]
fn a_change_that_went_on_from_the_head_of_one_on_it_still_lands_what_it_stood_at_before() {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let root = file_commit(&mut store, &[], 1, &[("a", AS_IT_WAS)]);
    let own = file_commit(&mut store, &[root], 2, &[("a", LOW)]);
    let on_it: Files = &[("a", LOW), ("c", b"waits\n")];
    let waits = file_commit(&mut store, &[own], 3, on_it);
    let upper = file_commit(&mut store, &[own], 4, &[("a", LOW_UP)]);
    let branches = [(MAIN, root), (OTHER, own), (WAITS, waits), (UPPER, upper)];
    let sandbox = founded_with(&store, &branches);
    let other = open(&sandbox, OTHER);
    let n = open(&sandbox, WAITS);
    push(&sandbox, OWNER, "project", &[(own, waits, OTHER)], &[]).unwrap();
    assert_eq!(head(&sandbox, OTHER), waits);
    let without_it: Files = &[("a", LOW), ("z", b"other\n")];
    goes_on(&sandbox, &mut store, OTHER, &[], without_it);
    land_change(&sandbox, other, OTHER);
    land(&sandbox, UPPER, MAIN);
    let files: Files = &[("a", LOW_UP), ("z", b"other\n")];
    assert_eq!(tree_at(&sandbox, MAIN), tree_with(&mut store, files));
    land_change(&sandbox, n, WAITS);
    let files: Files = &[("a", LOW_UP), ("c", b"waits\n"), ("z", b"other\n")];
    assert_eq!(tree_at(&sandbox, MAIN), tree_with(&mut store, files));
}

// As builds before task 2669 left what they made: a squash also made from the commits of an open change its
// source had taken in, and a rebased commit that landed with the head it was rebased from. The places go, which
// say what each commit was made from as well.
fn written_by_an_older_build(waits: &Waits, taken: Taken) {
    let places = [
        SPINES.prefix(),
        BROUGHT_BY.prefix(),
        PLACED_BY_TREE.prefix(),
        TAKEN_IN_BY.prefix(),
        LANDED_IN.prefix(),
    ];
    let is_a_place = |key: &[u8]| places.iter().any(|each| key.starts_with(each.as_bytes()));
    let mut forge = waits.sandbox.forge.borrow_mut();
    forge.state.retain(|key, _| !is_a_place(key));
    drop(forge);
    let ctx = waits.sandbox.exec(1);
    let landed_itself = matches!(
        taken,
        Taken::AtItsHeadThenRebasedAndForwardedTo | Taken::AtItsHeadThenRebasedAndGoneOnFrom
    );
    for (made, mut row) in MADE_FROM.all(&ctx).unwrap() {
        let is_of_the_one_that_waits = waits.taken_in.iter().any(|id| id.as_bytes() == made);
        if is_of_the_one_that_waits {
            continue;
        }
        let taken_in = waits.taken_in.iter().map(|id| id.as_bytes().to_vec());
        row.commits.extend(taken_in);
        row.commits.sort();
        if landed_itself {
            row.rebased = Some(waits.stood.as_bytes().to_vec());
        }
        MADE_FROM.put(&ctx, &made, &row);
    }
}

fn upgraded(sandbox: &MemorySandbox) {
    let walk = b"commits of other open changes";
    let is_its_place = |key: &[u8]| key.windows(walk.len()).any(|part| part == walk);
    let walked = || {
        let forge = sandbox.forge.borrow();
        forge.state.keys().any(|key| is_its_place(key))
    };
    assert!(walked(), "a founding has nothing to walk");
    let mut forge = sandbox.forge.borrow_mut();
    forge.state.retain(|key, _| !is_its_place(key));
    drop(forge);
    signed_op(sandbox, STRANGER, 1, &Op::CarryOn).unwrap();
    assert!(walked());
    come_to_rest(sandbox);
}

#[test]
fn a_change_an_older_build_said_had_landed_lands_whole_once_forge_is_upgraded() {
    let without_its_first_lines: Files = &[
        ("a", AS_IT_WAS),
        ("b", b"main\n"),
        ("d", b"later\n"),
        ("z", b"other\n"),
    ];
    let whole: Files = &[
        ("a", LOW),
        ("b", b"main\n"),
        ("c", b"waits\n"),
        ("d", b"later\n"),
        ("z", b"other\n"),
    ];
    for taken in EVERY_WAY {
        for (upgrades, lands) in [(false, without_its_first_lines), (true, whole)] {
            let mut waits =
                waits_while_another_takes_it_in_and_lands(Taker::AChange, taken, WITHOUT_IT);
            written_by_an_older_build(&waits, taken);
            if upgrades {
                upgraded(&waits.sandbox);
            }
            let later: Files = &[("a", LOW), ("c", b"waits\n"), ("d", b"later\n")];
            goes_on(&waits.sandbox, &mut waits.store, WAITS, &[], later);
            land_change(&waits.sandbox, waits.n, WAITS);
            assert_eq!(
                tree_at(&waits.sandbox, MAIN),
                tree_with(&mut waits.store, lands),
                "{taken:?}, {upgrades}"
            );
        }
    }
}

#[test]
fn an_upgrade_leaves_what_a_landed_change_shared_with_the_one_opened_at_its_head() {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let root = file_commit(&mut store, &[], 1, &[("a", AS_IT_WAS)]);
    let shared = file_commit(&mut store, &[root], 2, &[("a", LOW)]);
    let sandbox = founded_with(&store, &[(MAIN, root), (LOWER, shared), (UPPER, shared)]);
    let [lower, upper] = [LOWER, UPPER].map(|branch| open(&sandbox, branch));
    let own: Files = &[("a", LOW), ("c", b"up\n")];
    goes_on(&sandbox, &mut store, UPPER, &[], own);
    land_change(&sandbox, lower, LOWER);
    let rows = MADE_FROM.all(&sandbox.reads(1)).unwrap();
    upgraded(&sandbox);
    assert_eq!(MADE_FROM.all(&sandbox.reads(1)).unwrap(), rows);
    goes_on(&sandbox, &mut store, MAIN, &[], &[("a", LOW_UP)]);
    land_change(&sandbox, upper, UPPER);
    let files: Files = &[("a", LOW_UP), ("c", b"up\n")];
    assert_eq!(tree_at(&sandbox, MAIN), tree_with(&mut store, files));
}

#[test]
fn a_branch_opened_after_another_landed_without_its_lines_has_them_again_by_a_merge_git_made() {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let root = file_commit(&mut store, &[], 1, &[("a", AS_IT_WAS)]);
    let own: Files = &[("a", LOW), ("c", b"waits\n")];
    let waits = file_commit(&mut store, &[root], 2, own);
    let other = file_commit(&mut store, &[waits], 3, WITHOUT_IT);
    let sandbox = founded_with(&store, &[(MAIN, root), (WAITS, waits), (OTHER, other)]);
    let n = open(&sandbox, OTHER);
    land_change(&sandbox, n, OTHER);
    let n = open(&sandbox, WAITS);
    let main = head(&sandbox, MAIN);
    goes_on(&sandbox, &mut store, WAITS, &[main], WITH_IT);
    land_change(&sandbox, n, WAITS);
    assert_eq!(tree_at(&sandbox, MAIN), tree_with(&mut store, WITH_IT));
}
