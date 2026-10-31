//! Stale-root collection: a finished mark keeps every rooted object, Release lets go only of
//! what no root reaches, and a root set after the mark reopens it.

mod common;
use common::story::*;
use common::*;
use forge::{CollectPhase, CollectStep, Collection, ListPage, blob_id_of};
use program::BlobId;

fn seeded() -> (Rig, Story) {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    (rig, story)
}

fn id(hex: &str) -> BlobId {
    blob_id_of(&Oid::from_hex(Hash::Sha1, hex.as_bytes()).unwrap())
}

fn collect(rig: &mut Rig, step: CollectStep) -> Collection {
    let bytes = rig.execute(&Op::Collect { step }).unwrap();
    abi::decode(&bytes).unwrap()
}

fn mark(rig: &mut Rig) -> Collection {
    collect(rig, CollectStep::Mark { limit: 100_000 })
}

fn list(rig: &Rig, hexes: &[&String]) -> BlobId {
    let lines: String = hexes.iter().map(|hex| format!("sha1:{hex}\n")).collect();
    held_blob(&rig.sandbox, "list", lines.as_bytes())
}

fn release(list: BlobId) -> CollectStep {
    CollectStep::Release {
        list,
        from: 0,
        limit: 100,
    }
}

fn unkept(rig: &Rig, list: BlobId) -> Option<ListPage> {
    let query = Query::Collection {
        list: Some(list),
        from: 0,
        limit: 100,
    };
    let Reply::Collection { page, .. } = abi::decode(&rig.query(&query).unwrap()).unwrap() else {
        panic!("collection reply")
    };
    page
}

fn held(rig: &Rig, hex: &str) -> bool {
    let ctx = rig.sandbox.forge.exec(MockHost::env("forge"));
    ctx.blob_stat(id(hex)).is_some()
}

fn drop_unrelated(rig: &mut Rig, story: &Story) {
    rig.execute(&Op::DeleteBranch {
        repo: REPO.into(),
        branch: b"refs/heads/unrelated".to_vec(),
        expected: story.unrelated.clone(),
    })
    .unwrap();
}

#[test]
fn release_lets_go_only_of_what_no_root_reaches() {
    let (mut rig, story) = seeded();
    drop_unrelated(&mut rig, &story);
    let marked = mark(&mut rig);
    assert_eq!(marked.phase, CollectPhase::Marked);
    let named = list(&rig, &[&story.unrelated, &story.conflict, &story.root]);
    let candidates = unkept(&rig, named).unwrap();
    assert_eq!((candidates.listed, candidates.unkept), (3, 1));
    assert_eq!(candidates.next, None);
    let released = collect(&mut rig, release(named));
    assert_eq!(released.released, 1);
    assert_eq!(released.released_bytes, candidates.unkept_bytes);
    assert!(!held(&rig, &story.unrelated));
    for rooted in [&story.root, &story.feature, &story.clean, &story.conflict] {
        assert!(held(&rig, rooted), "{rooted} is rooted and stays");
    }
    assert_eq!(unkept(&rig, named).unwrap().unkept, 0);
}

#[test]
fn release_waits_for_a_finished_mark() {
    let (mut rig, story) = seeded();
    drop_unrelated(&mut rig, &story);
    let named = list(&rig, &[&story.unrelated]);
    let refused = rig.refused(&Op::Collect {
        step: release(named),
    });
    assert_eq!(refused.code, program::code::WRONG_STATE);
    assert_eq!(unkept(&rig, named), None);
    assert!(held(&rig, &story.unrelated));
}

#[test]
fn a_root_set_after_the_mark_reopens_it_and_keeps_its_objects() {
    let (mut rig, story) = seeded();
    drop_unrelated(&mut rig, &story);
    assert_eq!(mark(&mut rig).phase, CollectPhase::Marked);
    let zero = Hash::Sha1.zero();
    let unrelated = Oid::from_hex(Hash::Sha1, story.unrelated.as_bytes()).unwrap();
    rig.execute(&Op::Push {
        repo: REPO.into(),
        request: push_request(&[(zero, unrelated, "refs/heads/back")]),
        pack: None,
    })
    .unwrap();
    let named = list(&rig, &[&story.unrelated]);
    let refused = rig.refused(&Op::Collect {
        step: release(named),
    });
    assert_eq!(refused.code, program::code::WRONG_STATE);
    assert_eq!(mark(&mut rig).phase, CollectPhase::Marked);
    assert_eq!(unkept(&rig, named).unwrap().unkept, 0);
    let released = collect(&mut rig, release(named));
    assert_eq!(released.released, 0);
    assert!(held(&rig, &story.unrelated));
}

#[test]
fn finish_clears_the_mark_and_the_next_mark_starts_a_new_generation() {
    let (mut rig, _story) = seeded();
    let first = mark(&mut rig);
    assert!(first.kept > 0);
    let finished = collect(&mut rig, CollectStep::Finish { limit: 100_000 });
    assert_eq!(finished.phase, CollectPhase::Finished);
    let ctx = rig.sandbox.forge.exec(MockHost::env("forge"));
    let left = forge::tables::KEPT.all(&ctx).unwrap();
    assert!(left.is_empty());
    let second = mark(&mut rig);
    assert_eq!(second.generation, first.generation + 1);
    assert_eq!(second.kept, first.kept);
}

#[test]
fn a_release_reads_its_list_a_page_at_a_time() {
    let (mut rig, story) = seeded();
    drop_unrelated(&mut rig, &story);
    mark(&mut rig);
    let named = list(&rig, &[&story.root, &story.unrelated, &story.conflict]);
    let query = |from| Query::Collection {
        list: Some(named),
        from,
        limit: 1,
    };
    let mut pages = Vec::new();
    let mut from = Some(0);
    while let Some(at) = from {
        let reply = abi::decode(&rig.query(&query(at)).unwrap()).unwrap();
        let Reply::Collection { page, .. } = reply else {
            panic!("a collection reply")
        };
        let page = page.expect("a page");
        from = page.next;
        pages.push((page.listed, page.unkept));
    }
    let listed: u64 = pages.iter().map(|(listed, _)| listed).sum();
    let unkept: u64 = pages.iter().map(|(_, unkept)| unkept).sum();
    assert_eq!((listed, unkept), (3, 1));
    let bad = held_blob(&rig.sandbox, "list", b"md5:00\n");
    let refused = rig.refused(&Op::Collect { step: release(bad) });
    assert_eq!(refused.code, program::code::INVALID_INPUT);
}

#[test]
fn a_zero_limit_and_a_second_finish_are_refused() {
    let (mut rig, _story) = seeded();
    let refused = rig.refused(&Op::Collect {
        step: CollectStep::Mark { limit: 0 },
    });
    assert_eq!(refused.code, program::code::INVALID_INPUT);
    mark(&mut rig);
    collect(&mut rig, CollectStep::Finish { limit: 100_000 });
    let again = rig.refused(&Op::Collect {
        step: CollectStep::Finish { limit: 100_000 },
    });
    assert_eq!(again.code, program::code::WRONG_STATE);
}

#[test]
fn a_stage_stays_rooted_for_its_blocks_whatever_marks_run() {
    let (mut rig, story) = seeded();
    drop_unrelated(&mut rig, &story);
    mark(&mut rig);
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
    let named = list(&rig, &[&story.unrelated]);
    for _ in 0..2 {
        collect(&mut rig, CollectStep::Finish { limit: 100_000 });
        mark(&mut rig);
        assert_eq!(
            unkept(&rig, named).unwrap().unkept,
            0,
            "a stage outlives any cycle"
        );
    }
    rig.height += forge::STAGE_ROOTED_BLOCKS;
    collect(&mut rig, CollectStep::Finish { limit: 100_000 });
    mark(&mut rig);
    assert_eq!(unkept(&rig, named).unwrap().unkept, 1);
    let ctx = rig.sandbox.forge.exec(MockHost::env("forge"));
    assert!(forge::tables::STAGED.all(&ctx).unwrap().is_empty());
}
