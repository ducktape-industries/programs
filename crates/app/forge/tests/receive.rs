//! `Receive` over forge: a push in one run stores its objects and moves its refs as a `Push` does, a
//! part with no refs is kept until a later run moves one, each refused ref says why, and a pack out
//! of order stores nothing.
use crate::common;

use common::*;
use forge::RefDecided;
use gitcore::pack::entry;

const REPO: &str = "project";
const MAIN: &str = "refs/heads/main";
const TOPIC: &str = "refs/heads/topic";

fn seated() -> MemorySandbox {
    let sandbox = founded();
    create(&sandbox, REPO, HashKind::Sha1);
    sandbox
}

fn zero() -> Oid {
    Hash::Sha1.zero()
}

struct Asked<'a> {
    pack: &'a [u8],
    from: u64,
    shallow: &'a [Oid],
    refs: &'a [(Oid, Oid, &'a str)],
}

fn receive(sandbox: &MemorySandbox, asked: Asked<'_>) -> Result<Received, program::Error> {
    let output = with_pack(sandbox, asked.pack, |pack| {
        let from = asked.from;
        let op = Op::Receive {
            repo: REPO.into(),
            pack: pack.map(|pack| PackFrom { pack, from }),
            shallow: asked.shallow.iter().map(Oid::to_hex).collect(),
            refs: ref_moves(asked.refs),
        };
        act(sandbox, OWNER, &op)
    })?;
    Ok(abi::decode(&output).unwrap())
}

fn received(sandbox: &MemorySandbox, pack: &[u8], refs: &[(Oid, Oid, &str)]) -> Received {
    let asked = Asked {
        pack,
        from: 0,
        shallow: &[],
        refs,
    };
    receive(sandbox, asked).unwrap()
}

fn moved(name: &str) -> RefDecided {
    RefDecided {
        name: name.as_bytes().to_vec(),
        refused: None,
    }
}

fn stages(sandbox: &MemorySandbox) -> usize {
    let forge = sandbox.forge.borrow();
    let staged = |key: &&Vec<u8>| key.starts_with(b"collect-staged-in/");
    forge.state.keys().filter(staged).count()
}

fn two_commits() -> (MemoryObjects, Oid, Oid) {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let first = file_commit(&mut store, &[], 1, &[("one", b"1")]);
    let second = file_commit(&mut store, &[first], 2, &[("two", b"2")]);
    (store, first, second)
}

#[test]
fn a_push_one_run_holds_moves_its_refs_and_leaves_no_stage() {
    let sandbox = seated();
    let (store, first, second) = two_commits();
    let pack = pack_of(&store, &ids_as_receive_takes_them(&store));
    let refs = [(zero(), first, TOPIC), (zero(), second, MAIN)];
    let whole = received(&sandbox, &pack, &refs);
    assert_eq!(whole.next, None);
    assert_eq!(whole.refs, [moved(TOPIC), moved(MAIN)]);
    assert_eq!(refs_of(&sandbox, REPO)[MAIN], second.to_hex());
    assert_eq!(stages(&sandbox), 0);
}

#[test]
fn a_part_with_no_refs_is_kept_for_the_run_that_moves_one_or_given_up() {
    let sandbox = seated();
    let (store, _, second) = two_commits();
    let part = received(
        &sandbox,
        &pack_of(&store, &ids_as_receive_takes_them(&store)),
        &[],
    );
    assert_eq!((part.refs.len(), part.next), (0, None));
    assert_eq!(stages(&sandbox), 1, "the commit nothing in it names");
    come_to_rest(&sandbox);
    let last = received(&sandbox, b"", &[(zero(), second, MAIN)]);
    assert_eq!(last.refs, [moved(MAIN)]);
    assert_eq!(stages(&sandbox), 0);

    let mut later = MemoryObjects::new(Hash::Sha1);
    let given_up = file_commit(&mut later, &[second], 3, &[("three", b"3")]);
    let pack = pack_of(&later, &ids_as_receive_takes_them(&later));
    assert_eq!(received(&sandbox, &pack, &[]).next, None);
    come_to_rest(&sandbox);
    assert!(holds(&sandbox, given_up));
    act(&sandbox, OWNER, &Op::Unstage { repo: REPO.into() }).unwrap();
    assert_eq!(stages(&sandbox), 0);
    come_to_rest(&sandbox);
    assert!(all_ids(&later).iter().all(|id| !holds(&sandbox, *id)));
    assert!(store.ids().all(|id| holds(&sandbox, *id)));
}

#[test]
fn each_ref_that_may_not_move_says_why_and_the_others_move() {
    let sandbox = seated();
    let (store, first, second) = two_commits();
    let pack = pack_of(&store, &ids_as_receive_takes_them(&store));
    received(&sandbox, &pack, &[(zero(), second, MAIN)]);
    let missing = Oid::from_hex(Hash::Sha1, "ab".repeat(20)).unwrap();
    let refs = [
        (second, first, MAIN),
        (zero(), missing, "refs/heads/missing"),
        (first, second, TOPIC),
        (zero(), first, "refs/heads/kept"),
        (zero(), second, "refs/heads/kept"),
    ];
    let decided = received(&sandbox, b"", &refs).refs;
    let is_refused: Vec<bool> = decided
        .iter()
        .map(|decided| decided.refused.is_some())
        .collect();
    assert_eq!(is_refused, [true, true, true, false, true], "{decided:?}");
    let held = refs_of(&sandbox, REPO);
    assert_eq!(held[MAIN], second.to_hex());
    assert_eq!(held["refs/heads/kept"], first.to_hex());
    assert_eq!(held.len(), 2);
}

#[test]
fn a_shallow_clones_push_names_the_commits_it_brings_without_their_parents() {
    let sandbox = seated();
    let (store, first, second) = two_commits();
    let mut ids = ids_as_receive_takes_them(&store);
    ids.retain(|id| *id != first);
    let pack = pack_of(&store, &ids);
    let refs = [(zero(), second, MAIN)];
    let asked = |shallow| Asked {
        pack: &pack,
        from: 0,
        shallow,
        refs: &refs,
    };
    receive(&sandbox, asked(&[])).unwrap_err();
    assert!(refs_of(&sandbox, REPO).is_empty());
    assert_eq!(receive(&sandbox, asked(&[second])).unwrap().next, None);
    assert_eq!(refs_of(&sandbox, REPO)[MAIN], second.to_hex());
}

#[test]
fn a_run_goes_on_from_the_byte_named_and_from_inside_an_entry_stores_nothing() {
    let sandbox = seated();
    let (store, _, second) = two_commits();
    let ids = ids_as_receive_takes_them(&store);
    let (head, tail) = ids.split_at(2);
    let ahead = received(&sandbox, &pack_of(&store, head), &[]);
    assert_eq!(ahead.next, None);
    let sizes = head.iter().map(|id| {
        let object = store.get(id).unwrap().unwrap();
        entry(object.kind, &object.body).len() as u64
    });
    let from = 12 + sizes.sum::<u64>();
    let whole = pack_of(&store, &ids);
    let refs = [(zero(), second, MAIN)];
    let asked = |from| Asked {
        pack: &whole,
        from,
        shallow: &[],
        refs: &refs,
    };
    receive(&sandbox, asked(from + 1)).unwrap_err();
    assert!(refs_of(&sandbox, REPO).is_empty());
    assert_eq!(receive(&sandbox, asked(from)).unwrap().refs, [moved(MAIN)]);
    assert!(!tail.is_empty());
}

#[test]
fn a_pack_in_gits_own_order_stores_nothing() {
    let sandbox = seated();
    let (store, _, second) = two_commits();
    let mut ids = ids_as_receive_takes_them(&store);
    ids.reverse();
    let pack = pack_of(&store, &ids);
    let refs = [(zero(), second, MAIN)];
    let asked = Asked {
        pack: &pack,
        from: 0,
        shallow: &[],
        refs: &refs,
    };
    receive(&sandbox, asked).unwrap_err();
    assert_eq!(stages(&sandbox), 0);
    let taken_whole = push(&sandbox, OWNER, REPO, &refs, &pack).unwrap();
    assert_eq!(taken_whole, ["unpack ok", "ok refs/heads/main"]);
}

#[test]
fn a_ref_under_or_over_another_is_refused_since_no_clone_could_hold_both() {
    let sandbox = seated();
    let (store, first, second) = two_commits();
    let pack = pack_of(&store, &ids_as_receive_takes_them(&store));
    let (under, over) = ("refs/heads/topic/deep", "refs/heads/topic");
    let decided = received(
        &sandbox,
        &pack,
        &[(zero(), first, over), (zero(), second, under)],
    );
    assert_eq!(decided.refs[0], moved(over));
    let why = decided.refs[1]
        .refused
        .clone()
        .expect("it lies under another");
    assert!(why.contains(over), "{why}");
    let pushed = push(&sandbox, OWNER, REPO, &[(zero(), second, under)], b"");
    let error = pushed.unwrap_err();
    assert_eq!(error.code, code::WRONG_STATE);

    let configure = Op::Configure {
        repo: REPO.into(),
        settings: Settings {
            allow_delete: true,
            ..Settings::default()
        },
    };
    act(&sandbox, OWNER, &configure).unwrap();
    let in_its_place = [(first, zero(), over), (zero(), second, under)];
    let decided = received(&sandbox, b"", &in_its_place).refs;
    assert_eq!(decided, [moved(over), moved(under)]);
    let decided = received(&sandbox, b"", &[(zero(), first, over)]).refs;
    let why = decided[0].refused.clone().expect("another lies under it");
    assert!(why.contains(under), "{why}");
    let beside = "refs/heads/topic-2";
    let decided = received(&sandbox, b"", &[(zero(), first, beside)]).refs;
    assert_eq!(decided, [moved(beside)]);
}
