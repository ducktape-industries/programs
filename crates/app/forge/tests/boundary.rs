//! Shallow boundaries: a push that names a commit `shallow` lands it without its parents and
//! `Boundaries` names it; history stops there until its parents land, from any repository.
use crate::common;
use common::*;
use gitcore::walk::{Walk, closure};
use gitcore::wire::pktline;

const REPO: &str = "seeded";

struct Seeded {
    sandbox: MemorySandbox,
    source: MemoryObjects,
    root: Oid,
    middle: Oid,
    tip: Oid,
}

fn listed(source: &MemoryObjects, want: Oid, haves: &[Oid]) -> Vec<Oid> {
    let closed = closure(source, Walk::of(&[want], haves), 1024).unwrap();
    closed.listed.into_iter().map(|listed| listed.id).collect()
}

fn shallow_push(
    sandbox: &MemorySandbox,
    repo: &str,
    shallow: &[Oid],
    commands: &[(Oid, Oid, &str)],
    pack_bytes: &[u8],
) -> Vec<String> {
    let mut request = Vec::new();
    for boundary in shallow {
        pktline::push(&mut request, format!("shallow {boundary}").as_bytes());
    }
    request.extend_from_slice(&push_request(commands));
    let report = with_pack(sandbox, pack_bytes, |pack| {
        let op = Op::Push {
            repo: repo.into(),
            request,
            pack,
        };
        act(sandbox, OWNER, &op)
    })
    .unwrap();
    report_lines(&report)
}

fn boundaries(sandbox: &MemorySandbox, oids: &[Oid]) -> Vec<String> {
    let query = Query::Boundaries {
        repo: REPO.into(),
        oids: oids.iter().map(Oid::to_hex).collect(),
    };
    let reply: Reply = abi::decode(&ask(sandbox, &query).unwrap()).unwrap();
    let Reply::Boundaries { boundaries, .. } = reply else {
        panic!("Boundaries answers Boundaries");
    };
    boundaries
}

fn line() -> Seeded {
    let sandbox = founded();
    create(&sandbox, REPO, HashKind::Sha1);
    let mut source = MemoryObjects::new(Hash::Sha1);
    let root = file_commit(&mut source, &[], 1, &[("a", b"1")]);
    let middle = file_commit(&mut source, &[root], 2, &[("a", b"2")]);
    let tip = file_commit(&mut source, &[middle], 3, &[("a", b"3")]);
    Seeded {
        sandbox,
        source,
        root,
        middle,
        tip,
    }
}

fn seeded() -> Seeded {
    let seeded = line();
    let pack = pack_of(
        &seeded.source,
        &listed(&seeded.source, seeded.middle, &[seeded.root]),
    );
    let commands = [(Hash::Sha1.zero(), seeded.middle, "refs/heads/main")];
    let report = shallow_push(&seeded.sandbox, REPO, &[seeded.middle], &commands, &pack);
    assert_eq!(report, ["unpack ok", "ok refs/heads/main"]);
    seeded
}

#[test]
fn a_shallow_push_lands_a_commit_without_its_parents() {
    let seeded = seeded();
    let asked = [seeded.middle, seeded.root, seeded.tip];
    assert_eq!(
        boundaries(&seeded.sandbox, &asked),
        [seeded.middle.to_hex()]
    );
}

#[test]
fn a_tree_named_is_no_boundary() {
    let seeded = seeded();
    let middle = gitcore::Objects::get(&seeded.source, &seeded.middle)
        .unwrap()
        .unwrap();
    let tree = gitcore::Commit::parse(&middle.body, Hash::Sha1)
        .unwrap()
        .tree;
    let asked = [tree, seeded.middle];
    assert_eq!(
        boundaries(&seeded.sandbox, &asked),
        [seeded.middle.to_hex()]
    );
}

#[test]
fn a_push_on_top_of_the_boundary_moves_the_branch() {
    let seeded = seeded();
    let pack = pack_of(
        &seeded.source,
        &listed(&seeded.source, seeded.tip, &[seeded.middle]),
    );
    let commands = [(seeded.middle, seeded.tip, "refs/heads/main")];
    let report = shallow_push(&seeded.sandbox, REPO, &[seeded.middle], &commands, &pack);
    assert_eq!(report, ["unpack ok", "ok refs/heads/main"]);
    let asked = [seeded.middle, seeded.tip];
    assert_eq!(
        boundaries(&seeded.sandbox, &asked),
        [seeded.middle.to_hex()]
    );
}

#[test]
fn a_sibling_of_the_tip_over_the_boundary_is_no_fast_forward() {
    let mut seeded = seeded();
    let pack = pack_of(
        &seeded.source,
        &listed(&seeded.source, seeded.tip, &[seeded.middle]),
    );
    let commands = [(seeded.middle, seeded.tip, "refs/heads/main")];
    shallow_push(&seeded.sandbox, REPO, &[seeded.middle], &commands, &pack);
    let side = file_commit(&mut seeded.source, &[seeded.middle], 4, &[("a", b"4")]);
    let pack = pack_of(
        &seeded.source,
        &listed(&seeded.source, side, &[seeded.middle]),
    );
    let commands = [(seeded.tip, side, "refs/heads/main")];
    let report = shallow_push(&seeded.sandbox, REPO, &[seeded.middle], &commands, &pack);
    assert_eq!(report, ["unpack ok", "ng refs/heads/main non-fast-forward"]);
}

#[test]
fn the_boundary_lifts_once_its_parents_land_in_another_repository() {
    let seeded = seeded();
    create(&seeded.sandbox, "whole", HashKind::Sha1);
    let pack = pack_of(&seeded.source, &listed(&seeded.source, seeded.middle, &[]));
    let commands = [(Hash::Sha1.zero(), seeded.middle, "refs/heads/main")];
    let report = shallow_push(&seeded.sandbox, "whole", &[], &commands, &pack);
    assert_eq!(report, ["unpack ok", "ok refs/heads/main"]);
    assert!(boundaries(&seeded.sandbox, &[seeded.middle]).is_empty());
}

#[test]
fn the_same_push_without_the_shallow_line_is_refused() {
    let seeded = line();
    let pack = pack_of(
        &seeded.source,
        &listed(&seeded.source, seeded.middle, &[seeded.root]),
    );
    let commands = [(Hash::Sha1.zero(), seeded.middle, "refs/heads/main")];
    let report = shallow_push(&seeded.sandbox, REPO, &[], &commands, &pack);
    let unpacked = report[0] == "unpack ok";
    assert!(!unpacked, "{report:?}");
    assert!(boundaries(&seeded.sandbox, &[seeded.middle]).is_empty());
}
