//! Closed changes retain code endpoints when refs move, disappear or are recreated.

use crate::common;
use common::story::*;
use common::*;
use forge::{OpReply, Revision};

const FEATURE: &[u8] = b"refs/heads/feature";
const MAIN: &[u8] = b"refs/heads/main";

fn seeded() -> (Rig, Story) {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    (rig, story)
}

fn close(rig: &mut Rig, story: &Story) -> u64 {
    let bytes = rig.execute(&story.open("Retained change")).unwrap();
    let OpReply::Change { n, .. } = abi::decode(&bytes).unwrap() else {
        panic!("change reply")
    };
    rig.execute(&Op::ChangeClose {
        repo: REPO.into(),
        n,
    })
    .unwrap();
    n
}

fn heads(rig: &Rig, n: u64) -> (Option<String>, Option<String>) {
    let Reply::Change {
        change,
        source_head,
        target_head,
        ..
    } = abi::decode(&rig.query(&change(n)).unwrap()).unwrap()
    else {
        panic!("change reply")
    };
    assert_eq!(change.body, "The author's body.");
    (source_head, target_head)
}

fn push(rig: &mut Rig, name: &str, old: &str, new: &str) {
    let oid = |hex: &str| Oid::from_hex(Hash::Sha1, hex.as_bytes()).unwrap();
    let report = rig
        .execute(&Op::Push {
            repo: REPO.into(),
            request: push_request(&[(oid(old), oid(new), name)]),
            pack: None,
        })
        .unwrap();
    assert_eq!(
        report_lines(&report),
        ["unpack ok".to_owned(), format!("ok {name}")]
    );
}

fn delete(rig: &mut Rig, expected: &str) {
    rig.execute(&Op::DeleteBranch {
        repo: REPO.into(),
        branch: FEATURE.to_vec(),
        expected: expected.into(),
    })
    .unwrap();
}

fn without_saved_endpoints(rig: &Rig, n: u64) {
    let ctx = rig.sandbox.forge.exec(MockHost::env(forge::PROGRAM));
    forge::tables::CLOSED_HEADS.remove(&ctx, &(REPO.into(), n));
    for name in [FEATURE, MAIN] {
        forge::tables::INITIAL_REF_TARGETS.remove(&ctx, &(REPO.into(), name.to_vec()));
    }
}

#[test]
fn a_closed_change_keeps_its_pair_across_movement_deletion_and_recreation() {
    let (mut rig, mut story) = seeded();
    let first = close(&mut rig, &story);
    let original = heads(&rig, first);
    let later = story.push_follow_up(&mut rig, "later.txt", b"later\n");
    let second = close(&mut rig, &story);
    push(&mut rig, "refs/heads/main", &story.root, &later);
    delete(&mut rig, &later);
    let zero = Hash::Sha1.zero().to_hex();
    push(&mut rig, "refs/heads/feature", &zero, &story.root);
    assert_eq!(heads(&rig, first), original);
    assert_eq!(heads(&rig, second), (Some(later), Some(story.root)));
}

#[test]
fn older_closed_records_keep_visible_heads_through_push_delete_and_recreation() {
    let (mut rig, mut story) = seeded();
    let n = close(&mut rig, &story);
    without_saved_endpoints(&rig, n);
    let original = heads(&rig, n);
    let later = story.push_follow_up(&mut rig, "later.txt", b"later\n");
    rig.execute(&Op::Configure {
        repo: REPO.into(),
        settings: Settings {
            allow_delete: true,
            ..Settings::default()
        },
    })
    .unwrap();
    push(&mut rig, "refs/heads/main", &story.root, &later);
    let zero = Hash::Sha1.zero().to_hex();
    push(&mut rig, "refs/heads/feature", &later, &zero);
    push(&mut rig, "refs/heads/feature", &zero, &story.root);
    assert_eq!(heads(&rig, n), original);
    let Reply::Diff { page, .. } = abi::decode(
        &rig.query(&Query::Diff {
            repo: REPO.into(),
            base: original.1,
            head: original.0.unwrap(),
            path: None,
            page: PageRequest::first(bounds().page_size.into()),
        })
        .unwrap(),
    )
    .unwrap() else {
        panic!("diff reply")
    };
    assert!(!page.items.is_empty());
}

#[test]
fn an_absent_legacy_source_does_not_bind_to_a_new_branch_of_the_same_name() {
    let (mut rig, story) = seeded();
    let n = close(&mut rig, &story);
    delete(&mut rig, &story.feature);
    without_saved_endpoints(&rig, n);
    assert_eq!(heads(&rig, n).0, None);
    let zero = Hash::Sha1.zero().to_hex();
    push(&mut rig, "refs/heads/feature", &zero, &story.root);
    assert_eq!(heads(&rig, n), (None, Some(story.root)));
}

#[test]
fn open_changes_follow_refs_while_oid_sources_remain_exact_after_closing() {
    let (mut rig, mut story) = seeded();
    rig.execute(&story.open("Open")).unwrap();
    let later = story.push_follow_up(&mut rig, "later.txt", b"later\n");
    assert_eq!(heads(&rig, 1).0, Some(later.clone()));
    let mut open = story.open("Exact source");
    let Op::ChangeOpen { from, .. } = &mut open else {
        unreachable!()
    };
    *from = Revision::Oid(later.clone());
    rig.execute(&open).unwrap();
    rig.execute(&Op::ChangeClose {
        repo: REPO.into(),
        n: 2,
    })
    .unwrap();
    story.push_follow_up(&mut rig, "new.txt", b"new\n");
    assert_eq!(heads(&rig, 2), (Some(later), Some(story.root)));
}
