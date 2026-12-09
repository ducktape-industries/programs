//! Stale-root collection: forge alone steps it, a deleted ref starts it, Sweep lets go only of
//! what no root reaches, a root set after the mark reopens it, and a stage stays rooted.

mod common;
use common::story::*;
use common::*;
use forge::{CollectPhase, CollectStep, Collection, OpReply, blob_id_of};
use program::BlobId;

fn seeded() -> (Rig, Story) {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    (rig, story)
}

fn id(hex: &str) -> BlobId {
    blob_id_of(&Oid::from_hex(Hash::Sha1, hex.as_bytes()).unwrap())
}

fn held(rig: &Rig, hex: &str) -> bool {
    let forge = MockHost::env("forge").program;
    let host = rig.sandbox.forge.borrow();
    host.holders
        .get(&id(hex))
        .is_some_and(|holders| holders.contains(&forge))
}

fn delete(rig: &mut Rig, branch: &str, at: &str) {
    rig.execute(&Op::DeleteBranch {
        repo: REPO.into(),
        branch: format!("refs/heads/{branch}").into_bytes(),
        expected: at.to_owned(),
    })
    .unwrap();
}

fn collection(rig: &Rig) -> Option<Collection> {
    let ctx = rig.sandbox.reads(rig.height);
    forge::tables::COLLECTION.get(&ctx).unwrap()
}

fn next_block(rig: &mut Rig) {
    rig.advance();
    rig.sandbox.chain.at(rig.height, TIME);
}

fn blocks_until(rig: &mut Rig, generation: u64, phase: CollectPhase) -> Collection {
    for _ in 0..64 {
        next_block(rig);
        let Some(current) = collection(rig) else {
            continue;
        };
        if current.generation >= generation && current.phase == phase {
            return current;
        }
    }
    panic!("collection {generation} never reached {phase:?}");
}

fn blocks_until_finished(rig: &mut Rig, generation: u64) -> Collection {
    blocks_until(rig, generation, CollectPhase::Finished)
}

#[test]
fn a_deleted_ref_starts_a_collection_that_lets_go_of_what_no_root_reaches() {
    let (mut rig, story) = seeded();
    delete(&mut rig, "unrelated", &story.unrelated);
    let finished = blocks_until_finished(&mut rig, 1);
    assert!(finished.released > 0);
    assert!(!held(&rig, &story.unrelated));
    for rooted in [&story.root, &story.feature, &story.clean, &story.conflict] {
        assert!(held(&rig, rooted), "{rooted} is rooted and stays");
    }
}

#[test]
fn a_step_another_account_sends_is_refused_and_the_collection_goes_on() {
    let (mut rig, story) = seeded();
    delete(&mut rig, "unrelated", &story.unrelated);
    for step in [
        CollectStep::Mark { limit: 100 },
        CollectStep::Sweep { limit: 100 },
        CollectStep::Finish { limit: 100 },
        CollectStep::Release {
            list: id(&story.unrelated),
            from: 0,
            limit: 100,
        },
    ] {
        let refused = rig.refused(&Op::Collect { step });
        assert_eq!(refused.code, program::code::UNAUTHORIZED);
    }
    blocks_until_finished(&mut rig, 1);
    assert!(!held(&rig, &story.unrelated));
}

#[test]
fn a_root_set_in_the_block_the_mark_ends_reopens_it_and_keeps_its_objects() {
    let (mut rig, story) = seeded();
    delete(&mut rig, "unrelated", &story.unrelated);
    blocks_until(&mut rig, 1, CollectPhase::Marked);
    let zero = Hash::Sha1.zero();
    let unrelated = Oid::from_hex(Hash::Sha1, story.unrelated.as_bytes()).unwrap();
    let back = Op::Push {
        repo: REPO.into(),
        request: push_request(&[(zero, unrelated, "refs/heads/back")]),
        pack: None,
    };
    let (actor, height) = (rig.actor.clone(), rig.height);
    rig.sandbox
        .forge
        .attempt(|| signed_op(&rig.sandbox, &actor, height, &back))
        .unwrap();
    let reopened = collection(&rig).map(|c| c.phase);
    assert_eq!(reopened, Some(CollectPhase::WalkingStaged));
    blocks_until_finished(&mut rig, 1);
    assert!(held(&rig, &story.unrelated));
}

#[test]
fn finish_clears_the_mark_and_the_next_deletion_starts_a_new_generation() {
    let (mut rig, story) = seeded();
    delete(&mut rig, "unrelated", &story.unrelated);
    let first = blocks_until_finished(&mut rig, 1);
    assert!(first.kept > 0);
    let ctx = rig.sandbox.forge.exec(MockHost::env("forge"));
    assert!(forge::tables::KEPT.all(&ctx).unwrap().is_empty());
    delete(&mut rig, "feature", &story.feature);
    let second = blocks_until_finished(&mut rig, first.generation + 1);
    assert_eq!(second.generation, first.generation + 1);
}

#[test]
fn a_stage_stays_rooted_for_its_blocks_whatever_collections_run() {
    let (mut rig, story) = seeded();
    let unrelated = Oid::from_hex(Hash::Sha1, story.unrelated.as_bytes()).unwrap();
    let pack = held_blob(
        &rig.sandbox,
        forge::PACK_KIND,
        &pack_of(&story.objects, &[unrelated]),
    );
    rig.execute(&Op::Stage {
        repo: REPO.into(),
        pack,
    })
    .unwrap();
    delete(&mut rig, "unrelated", &story.unrelated);
    let first = blocks_until_finished(&mut rig, 1);
    assert!(
        held(&rig, &story.unrelated),
        "a stage outlives a collection"
    );
    rig.height += forge::STAGE_ROOTED_BLOCKS;
    delete(&mut rig, "feature", &story.feature);
    blocks_until_finished(&mut rig, first.generation + 1);
    assert!(!held(&rig, &story.unrelated));
    let ctx = rig.sandbox.forge.exec(MockHost::env("forge"));
    assert!(forge::tables::STAGED.all(&ctx).unwrap().is_empty());
}

#[test]
fn a_closed_change_keeps_no_commit_once_its_branch_is_deleted() {
    let (mut rig, story) = seeded();
    let opened = rig.execute(&story.open("Feature")).unwrap();
    let OpReply::Change { n, .. } = abi::decode(&opened).unwrap() else {
        panic!("a change")
    };
    rig.execute(&Op::ChangeClose {
        repo: REPO.into(),
        n,
    })
    .unwrap();
    delete(&mut rig, "feature", &story.feature);
    blocks_until_finished(&mut rig, 1);
    assert!(!held(&rig, &story.feature));
    assert!(held(&rig, &story.root));
}

#[test]
fn a_merged_change_keeps_its_merge_commit_and_lets_its_branch_go() {
    let (mut rig, story) = seeded();
    let opened = rig
        .execute(&Op::ChangeOpen {
            repo: REPO.into(),
            from: reference("clean"),
            into: b"refs/heads/main".to_vec(),
            title: "Clean".into(),
            body: String::new(),
            reviewers: Vec::new(),
        })
        .unwrap();
    let OpReply::Change { n, .. } = abi::decode(&opened).unwrap() else {
        panic!("a change")
    };
    let merged = rig
        .execute(&Op::SquashMerge {
            repo: REPO.into(),
            into: b"refs/heads/main".to_vec(),
            from: reference("clean"),
            expected_into: story.root.clone(),
            expected_from: story.clean.clone(),
            message: None,
            change: Some(n),
        })
        .unwrap();
    let OpReply::Merged { oid, .. } = abi::decode(&merged).unwrap() else {
        panic!("a merge")
    };
    delete(&mut rig, "clean", &story.clean);
    blocks_until_finished(&mut rig, 1);
    assert!(held(&rig, &oid));
    assert!(!held(&rig, &story.clean));
}
