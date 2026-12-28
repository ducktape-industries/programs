use crate::common;
use common::story::*;
use common::*;
use forge::{MergeStanding, MergeWay};

fn opened(from: &str) -> (Rig, Story) {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&Op::ChangeOpen {
        repo: REPO.into(),
        from: reference(from),
        into: b"refs/heads/main".to_vec(),
        title: "Standing".into(),
        body: String::new(),
        reviewers: vec![Principal::Account(2)],
    })
    .unwrap();
    (rig, story)
}

#[test]
fn the_op_a_change_stands_to_merge_by_follows_its_target_and_merges_it() {
    let (mut rig, story) = opened("feature");
    assert_eq!(
        merge_standing(&rig, 1),
        MergeStanding {
            way: MergeWay::Merge {
                expected_into: story.root.clone(),
                expected_from: story.feature.clone(),
                result: story.feature.clone(),
            },
            review_required: false,
            left: None,
        }
    );
    story.push_main_to_clean(&mut rig);
    let MergeWay::SquashMerge {
        expected_into,
        expected_from,
    } = merge_standing(&rig, 1).way
    else {
        panic!("diverged branches merge by a squash");
    };
    assert_eq!(
        (&expected_into, &expected_from),
        (&story.clean, &story.feature)
    );
    rig.execute(&Op::SquashMerge {
        repo: REPO.into(),
        into: b"refs/heads/main".to_vec(),
        from: reference("feature"),
        expected_into,
        expected_from,
        message: None,
        change: Some(1),
    })
    .unwrap();
    let why = merge_blocked(&rig, 1);
    assert!(why.contains("no longer open"), "{why}");
}

#[test]
fn a_change_no_op_merges_says_what_stands_in_its_way() {
    let (mut rig, _) = opened("unrelated");
    let why = merge_blocked(&rig, 1);
    assert!(why.contains("share no history"), "{why}");
    rig.execute(&Op::Archive {
        repo: REPO.into(),
        archived: true,
    })
    .unwrap();
    let why = merge_blocked(&rig, 1);
    assert!(why.contains("archived"), "{why}");
}

#[test]
fn a_change_its_target_already_contains_or_whose_branch_is_gone_says_so() {
    let (mut rig, story) = opened("clean");
    story.push_main_to_clean(&mut rig);
    let why = merge_blocked(&rig, 1);
    assert!(why.contains("already contains"), "{why}");
    rig.execute(&Op::Configure {
        repo: REPO.into(),
        settings: Settings {
            allow_delete: true,
            ..Settings::default()
        },
    })
    .unwrap();
    let source = Oid::from_hex(Hash::Sha1, &story.clean).unwrap();
    rig.execute(&Op::Push {
        repo: REPO.into(),
        request: push_request(&[(source, Hash::Sha1.zero(), "refs/heads/clean")]),
        pack: None,
    })
    .unwrap();
    let why = merge_blocked(&rig, 1);
    assert!(why.contains("no longer exists"), "{why}");
}
