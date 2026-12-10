//! The collection a node forge is placed on works out off chain, as forge's own blocks see it: a
//! deleted ref only counts as gone, Reaches answers what each object names, and an account that
//! is no such node cannot step a collection.

mod common;
use common::story::*;
use common::*;
use forge::{Unreached, UnreachedStep, blob_id_of};
use gitcore::{Commit, Objects};

fn seeded() -> (Rig, Story) {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    (rig, story)
}

fn oid(hex: &str) -> Oid {
    Oid::from_hex(Hash::Sha1, hex.as_bytes()).unwrap()
}

fn held(rig: &Rig, hex: &str) -> bool {
    let forge = MockHost::env("forge").program;
    let host = rig.sandbox.forge.borrow();
    host.holders
        .get(&blob_id_of(&oid(hex)))
        .is_some_and(|holders| holders.contains(&forge))
}

fn unreached(rig: &Rig) -> Unreached {
    let answer = rig.query(&Query::Unreached).unwrap();
    match abi::decode::<Reply>(&answer).unwrap() {
        Reply::Unreached { unreached, .. } => unreached,
        other => panic!("Unreached answered {other:?}"),
    }
}

fn reaches(rig: &Rig, oids: Vec<Vec<u8>>) -> Result<Vec<Vec<Vec<u8>>>, program::Error> {
    let answer = rig.query(&Query::Reaches { oids })?;
    match abi::decode::<Reply>(&answer).unwrap() {
        Reply::Reaches { children, .. } => Ok(children),
        other => panic!("Reaches answered {other:?}"),
    }
}

#[test]
fn a_deleted_ref_counts_as_gone_and_no_block_walks_or_lets_go() {
    let (mut rig, story) = seeded();
    rig.execute(&Op::DeleteBranch {
        repo: REPO.into(),
        branch: b"refs/heads/unrelated".to_vec(),
        expected: story.unrelated.clone(),
    })
    .unwrap();
    for _ in 0..8 {
        rig.advance();
    }
    let state = unreached(&rig);
    assert_eq!(state.gone, 1);
    assert_eq!(state.done, 0);
    assert_eq!(state.open, None);
    assert!(held(&rig, &story.unrelated), "only forge's node lets go");
}

#[test]
fn an_account_that_is_no_node_forge_is_placed_on_steps_no_collection() {
    let (mut rig, story) = seeded();
    rig.execute(&Op::DeleteBranch {
        repo: REPO.into(),
        branch: b"refs/heads/unrelated".to_vec(),
        expected: story.unrelated.clone(),
    })
    .unwrap();
    let before = unreached(&rig);
    for step in [
        UnreachedStep::Open,
        UnreachedStep::Let {
            base: rig.height,
            read: rig.height,
            oids: vec![oid(&story.unrelated).as_bytes().to_vec()],
            unstaged: Vec::new(),
        },
        UnreachedStep::Close {
            base: rig.height,
            read: rig.height,
        },
    ] {
        rig.refused(&Op::Unreached { step });
    }
    assert_eq!(unreached(&rig), before);
    assert!(held(&rig, &story.unrelated));
}

#[test]
fn reaches_answers_what_each_object_names_and_nothing_for_one_forge_lacks() {
    let (rig, story) = seeded();
    let feature = oid(&story.feature);
    let body = story.objects.get(&feature).unwrap().unwrap().body;
    let commit = Commit::parse(&body, Hash::Sha1).unwrap();
    let named: Vec<Vec<u8>> = std::iter::once(commit.tree)
        .chain(commit.parents)
        .map(|oid| oid.as_bytes().to_vec())
        .collect();
    let children = reaches(&rig, vec![feature.as_bytes().to_vec(), vec![9; 20]]).unwrap();
    assert_eq!(children, vec![named, Vec::new()]);
}

#[test]
fn reaches_reads_at_most_push_walk_objects() {
    let (rig, story) = seeded();
    let walk = usize::try_from(bounds().push_walk).unwrap();
    let oids = vec![oid(&story.root).as_bytes().to_vec(); walk + 1];
    let refused = reaches(&rig, oids).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
}
