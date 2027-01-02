//! A pack's parts apart from any host: each object after what it needs, cycles found, parts within
//! their room, and a delta whose base the asker may lack made whole; and the rows that wake the code.
use std::collections::BTreeMap;

use forge_contract::{CommitInfo, GitSignature};
use gitcore::pack::{Limits, entry, index};
use gitcore::{Hash, Kind, Oid, oid_of};

use crate::newest::Newest;
use crate::objects::{Held, lacked, resolve};
use crate::order::{Parts, groups};

const MOST: usize = 1 << 20;

fn named(body: &[u8]) -> Oid {
    oid_of(Hash::Sha1, Kind::Blob, body).unwrap()
}

fn blob(body: &[u8]) -> (Oid, Held) {
    let held = Held {
        base: None,
        entry: entry(Kind::Blob, body),
    };
    (named(body), held)
}

fn objects(pack: &[u8]) -> usize {
    index(pack, Hash::Sha1, &Limits::generous(), |_| Ok(None))
        .unwrap()
        .len()
}

fn on(id: Oid, base: Oid, size: u8, instructions: &[u8]) -> (Oid, Held) {
    let delta = [&[size, size][..], instructions].concat();
    let whole = entry(Kind::Blob, &delta);
    let mut bytes = vec![(whole[0] & 0x8f) | (7 << 4)];
    bytes.extend_from_slice(base.as_bytes());
    bytes.extend_from_slice(&whole[1..]);
    let held = Held {
        base: Some(base),
        entry: bytes,
    };
    (id, held)
}

#[test]
fn every_object_comes_after_each_one_it_needs() {
    let edges = vec![vec![1, 2], vec![3], vec![3, 1], vec![], vec![0]];
    let order: Vec<u32> = groups(&edges).into_iter().flatten().collect();
    assert_eq!(order.len(), edges.len());
    let at = |id: u32| order.iter().position(|&had| had == id).unwrap();
    for (from, named) in (0..).zip(&edges) {
        for &to in named {
            assert!(at(to) < at(from), "{to} is needed by {from}: {order:?}");
        }
    }
}

#[test]
fn objects_that_need_each_other_are_one_group_and_the_rest_stand_alone() {
    let edges = vec![vec![1], vec![2], vec![1, 3], vec![]];
    let mut groups = groups(&edges);
    for group in &mut groups {
        group.sort();
    }
    assert_eq!(groups, vec![vec![3], vec![1, 2], vec![0]]);
}

#[test]
fn a_part_closes_before_the_entry_or_the_count_that_would_pass_its_room() {
    let small = blob(b"small").1.entry;
    let room = 12 + Hash::Sha1.size() + small.len() * 2;
    let mut parts = Parts::of(Hash::Sha1, room, 9);
    assert_eq!(parts.add(small.clone()).unwrap(), None);
    assert_eq!(parts.add(small.clone()).unwrap(), None);
    let full = parts.add(small.clone()).unwrap().unwrap();
    assert_eq!(full.len(), room);
    let mut counted = Parts::of(Hash::Sha1, usize::MAX, 1);
    assert_eq!(counted.add(small.clone()).unwrap(), None);
    assert!(counted.add(small).unwrap().is_some());
}

#[test]
fn an_object_larger_than_a_part_goes_alone_and_a_whole_pack_is_never_split() {
    let (_, large) = blob(&[1; 64]);
    let (_, small) = blob(b"small");
    let mut parts = Parts::of(Hash::Sha1, 1, 9);
    assert_eq!(parts.add(large.entry.clone()).unwrap(), None);
    let first = parts.add(small.entry.clone()).unwrap().unwrap();
    assert_eq!(objects(&first), 1);
    assert_eq!(objects(&parts.last().unwrap().unwrap()), 1);
    let mut whole = Parts::whole(Hash::Sha1);
    assert_eq!(whole.add(large.entry).unwrap(), None);
    assert_eq!(whole.add(small.entry).unwrap(), None);
    assert_eq!(objects(&whole.last().unwrap().unwrap()), 2);
}

#[test]
fn a_pack_of_nothing_is_still_one_part() {
    let parts = Parts::of(Hash::Sha1, 1, 9);
    assert_eq!(objects(&parts.last().unwrap().unwrap()), 0);
}

#[test]
fn a_delta_is_made_whole_from_its_chain_of_bases_asked_a_link_at_a_time() {
    let (root, held) = blob(b"abc");
    let middle = named(b"xbc");
    let top = named(b"xyc");
    let mut known = BTreeMap::from([on(top, middle, 3, &[1, b'x', 1, b'y', 0x91, 2, 1])]);
    assert_eq!(lacked(&known, &[top]), vec![middle]);
    known.extend([on(middle, root, 3, &[1, b'x', 0x91, 1, 2])]);
    assert_eq!(lacked(&known, &[top]), vec![root]);
    known.insert(root, held);
    assert!(lacked(&known, &[top]).is_empty());
    let mut whole = BTreeMap::new();
    resolve(&known, Hash::Sha1, MOST, &top, &mut whole).unwrap();
    assert_eq!(whole[&top], (Kind::Blob, b"xyc".to_vec()));
    assert_eq!(whole[&middle], (Kind::Blob, b"xbc".to_vec()));
}

/// Commit `id`, whose tree is the digit after it.
fn commit(id: u8, parents: &[u8]) -> CommitInfo {
    let somebody = GitSignature {
        name: b"dana".to_vec(),
        email: b"dana@example.org".to_vec(),
        time: 1,
        offset_minutes: 0,
    };
    CommitInfo {
        oid: hex(id),
        tree: hex(id + 1),
        parents: parents.iter().copied().map(hex).collect(),
        author: somebody.clone(),
        committer: somebody,
        message: Vec::new(),
    }
}

fn hex(digit: u8) -> String {
    format!("{digit:x}").repeat(40)
}

fn id(digit: u8) -> Oid {
    Oid::from_hex(Hash::Sha1, hex(digit)).unwrap()
}

fn goes(newest: &Newest) -> Vec<(Oid, Oid, Vec<Oid>)> {
    let begun = newest.begun(Hash::Sha1).unwrap();
    let commits = begun.listed.iter().zip(begun.next.trees);
    commits
        .map(|(commit, read)| (commit.id, read.tree, read.against))
        .collect()
}

#[test]
fn a_branch_nothing_was_given_of_goes_as_its_newest_commit_cut_from_its_parents() {
    let newest = Newest::alone(commit(0xa, &[8]));
    assert_eq!(goes(&newest), [(id(0xa), id(0xb), vec![])]);
    assert_eq!((newest.cut(), newest.from()), (vec![hex(0xa)], hex(0xa)));
    assert!(Newest::alone(commit(0xa, &[])).cut().is_empty());
}

/// Commit 2 was given before, and 6 is merged later from a branch that left before it.
fn since() -> Vec<CommitInfo> {
    vec![commit(0xa, &[8, 6]), commit(8, &[2]), commit(6, &[4])]
}

#[test]
fn a_branch_goes_on_from_the_commit_held_with_each_tree_read_against_what_the_asker_has() {
    let given = commit(2, &[0]);
    let newest = Newest::after(&hex(2), &given, since()).unwrap();
    let all = [
        (id(0xa), id(0xb), vec![id(3), id(7), id(9)]),
        (id(8), id(9), vec![id(3)]),
        (id(6), id(7), vec![id(3)]),
    ];
    assert_eq!(goes(&newest), all);
    assert_eq!((newest.cut(), newest.from()), (vec![hex(6)], hex(2)));
    let newest = Newest::after(&hex(8), &given, since()).unwrap();
    let later = [
        (id(0xa), id(0xb), vec![id(7), id(9)]),
        (id(6), id(7), vec![id(9)]),
    ];
    assert_eq!(goes(&newest), later);
    assert_eq!((newest.cut(), newest.from()), (vec![hex(6)], hex(8)));
}

/// An older commit named as held, or one of another repository, would bring what nobody gave it.
#[test]
fn a_commit_the_asker_was_not_given_brings_nothing_nor_does_a_branch_moved_off_the_one_it_was() {
    let given = commit(2, &[0]);
    let older_or_foreign_or_the_newest = [4, 0, 0xc, 0xa];
    for held in older_or_foreign_or_the_newest {
        assert!(Newest::after(&hex(held), &given, since()).is_none());
    }
    let rewritten = vec![commit(0xa, &[8]), commit(8, &[])];
    assert!(Newest::after(&hex(2), &given, rewritten).is_none());
    assert!(Newest::after(&hex(2), &given, Vec::new()).is_none());
}
#[test]
fn a_placement_takes_no_heads_and_follows_the_open_packs_and_who_else_is_placed() {
    use abi::role::halo::{Event, FOLLOW, FollowAsk, Heads, QUERY, QueryAsk};
    use forge_sync::{OPEN, PROGRAM};
    use program::awaiting::{Step, resume, start};
    use program::{MockHost, Placed as _};

    use crate::ForgeSyncHalo;
    assert_eq!(ForgeSyncHalo::HEADS, Heads::None);
    let host = MockHost::placed();
    let env = || MockHost::env(PROGRAM);
    let placed = abi::encode(&Event::Placed { id: 4 });
    let mut step = start::<ForgeSyncHalo>(host.exec(env()), &placed);
    let mut follows: Vec<FollowAsk> = Vec::new();
    while let Step::Parked(parked) = step {
        let calls = host.take_calls();
        assert_eq!(calls.len(), 1);
        let answer = match calls[0].target.as_str() {
            FOLLOW => {
                follows.push(abi::decode(&calls[0].payload).unwrap());
                Vec::new()
            }
            QUERY => {
                let QueryAsk { program, query } = abi::decode(&calls[0].payload).unwrap();
                let answered = match program.as_str() {
                    abi::role::PROGRAMS => {
                        followed_trait::mock::roster(&program, &query, &env().roles)
                    }
                    _ => followed_trait::mock::answered(&program, &query, |_| {
                        Ok(abi::encode(&halo_role::Reply::Slots {
                            slots: Vec::new(),
                            next: None,
                        }))
                    }),
                };
                answered.unwrap()
            }
            other => panic!("a placement that opens its follows asks no {other}"),
        };
        step = resume(parked, env(), calls[0].ticket, Ok(answer));
    }
    assert!(matches!(step, Step::Done(Ok(()))));
    let open = vec![OPEN.prefix().as_bytes().to_vec()];
    let packs = halo_queue::following(PROGRAM, open);
    assert_eq!(follows[0], packs);
    let ids: std::collections::BTreeSet<u32> = follows.iter().map(|ask| ask.id).collect();
    assert_eq!(ids.len(), follows.len());
    assert!(follows.iter().any(|ask| ask.program == abi::role::HALO));
}
