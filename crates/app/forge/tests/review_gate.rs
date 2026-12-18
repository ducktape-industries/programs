mod common;
use common::story::*;
use common::*;
use forge::{ReviewDraft, Verdict};

fn setup() -> (Rig, Story) {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Reviewed delivery")).unwrap();
    rig.execute(&Op::RequireReview {
        repo: REPO.into(),
        required: true,
    })
    .unwrap();
    (rig, story)
}

fn merge(story: &Story, raw: bool, change: Option<u64>) -> Op {
    merge_onto(story, raw, change, &story.root)
}

fn merge_onto(story: &Story, raw: bool, change: Option<u64>, target: &str) -> Op {
    if raw {
        Op::Merge {
            repo: REPO.into(),
            into: b"refs/heads/main".to_vec(),
            from: reference("feature"),
            expected_into: target.to_owned(),
            expected_from: story.feature.clone(),
            result: story.conflict.clone(),
            change,
        }
    } else {
        Op::SquashMerge {
            repo: REPO.into(),
            into: b"refs/heads/main".to_vec(),
            from: reference("feature"),
            expected_into: target.to_owned(),
            expected_from: story.feature.clone(),
            message: Some("Reviewed delivery".into()),
            change,
        }
    }
}

fn submit(rig: &mut Rig, story: &Story, actor: &[u8], verdict: Verdict, base: Option<String>) {
    rig.actor = actor.to_vec();
    rig.execute(&Op::ReviewSubmit {
        repo: REPO.into(),
        n: 1,
        review: ReviewDraft {
            commit_oid: story.feature.clone(),
            base_oid: base,
            verdict,
            body: "Independent result".into(),
            comments: vec![],
        },
    })
    .unwrap();
    rig.actor = TESTER.to_vec();
}

#[test]
fn both_merge_apis_require_an_open_change_and_an_approved_source() {
    for raw in [false, true] {
        let (mut rig, story) = setup();
        rig.refused(&merge(&story, raw, None));
        rig.refused(&merge(&story, raw, Some(1)));
        let stale = Story {
            objects: MemoryObjects::new(Hash::Sha1),
            root: story.root.clone(),
            feature: story.root.clone(),
            clean: story.clean.clone(),
            conflict: story.conflict.clone(),
            unrelated: story.unrelated.clone(),
        };
        submit(
            &mut rig,
            &stale,
            b"reviewer",
            Verdict::Approve,
            Some(story.root.clone()),
        );
        rig.refused(&merge(&story, raw, Some(1)));
        submit(
            &mut rig,
            &story,
            b"reviewer",
            Verdict::Comment,
            Some(story.root.clone()),
        );
        rig.refused(&merge(&story, raw, Some(1)));
        submit(
            &mut rig,
            &story,
            TESTER,
            Verdict::Approve,
            Some(story.root.clone()),
        );
        rig.refused(&merge(&story, raw, Some(1)));
        submit(
            &mut rig,
            &story,
            b"talker",
            Verdict::Approve,
            Some(story.root.clone()),
        );
        rig.refused(&merge(&story, raw, Some(1)));
        submit(
            &mut rig,
            &story,
            b"reviewer",
            Verdict::Approve,
            Some(story.root.clone()),
        );
        rig.execute(&merge(&story, raw, Some(1))).unwrap();
    }
}

#[test]
fn an_approval_holds_after_the_target_moves() {
    for raw in [false, true] {
        let (mut rig, story) = setup();
        submit(
            &mut rig,
            &story,
            b"reviewer",
            Verdict::Approve,
            Some(story.root.clone()),
        );
        rig.execute(&Op::Push {
            repo: REPO.into(),
            request: push_request(&[(
                Oid::from_hex(Hash::Sha1, &story.root).unwrap(),
                Oid::from_hex(Hash::Sha1, &story.clean).unwrap(),
                "refs/heads/main",
            )]),
            pack: None,
        })
        .unwrap();
        let error = rig.refused(&merge(&story, raw, Some(1)));
        assert_eq!(error.code, code::STALE);
        rig.execute(&merge_onto(&story, raw, Some(1), &story.clean))
            .unwrap();
    }
}

fn squash_from(from: &str, target: &str) -> Op {
    Op::SquashMerge {
        repo: REPO.into(),
        into: b"refs/heads/main".to_vec(),
        from: reference("feature"),
        expected_into: target.to_owned(),
        expected_from: from.to_owned(),
        message: Some("Reviewed delivery".into()),
        change: Some(1),
    }
}

fn approved_while_main_moves(rig: &mut Rig, story: &Story) {
    submit(
        rig,
        story,
        b"reviewer",
        Verdict::Approve,
        Some(story.root.clone()),
    );
    story.push_main_to_clean(rig);
}

#[test]
fn an_approval_covers_a_commit_that_only_merges_the_target_in_cleanly() {
    let (mut rig, mut story) = setup();
    approved_while_main_moves(&mut rig, &story);
    let clean = story.clean.clone();
    let merged = story.push_merge(&mut rig, &clean, &[]);
    rig.execute(&squash_from(&merged, &clean)).unwrap();
}

#[test]
fn a_merge_that_writes_anything_of_its_own_needs_a_new_approval() {
    let (mut rig, mut story) = setup();
    approved_while_main_moves(&mut rig, &story);
    let clean = story.clean.clone();
    let merged = story.push_merge(&mut rig, &clean, &[("own.txt", b"own\n".as_slice())]);
    let error = rig.refused(&squash_from(&merged, &clean));
    assert_eq!(error.code, code::WRONG_STATE);
    submit(
        &mut rig,
        &story,
        b"reviewer",
        Verdict::Approve,
        Some(clean.clone()),
    );
    rig.execute(&squash_from(&merged, &clean)).unwrap();
}

#[test]
fn a_merge_of_a_commit_the_target_does_not_hold_needs_a_new_approval() {
    let (mut rig, mut story) = setup();
    approved_while_main_moves(&mut rig, &story);
    let (root, clean) = (story.root.clone(), story.clean.clone());
    let side = story.push_branch(&mut rig, "side", &root, "side.txt", b"side\n");
    let merged = story.push_merge(&mut rig, &side, &[]);
    let error = rig.refused(&squash_from(&merged, &clean));
    assert_eq!(error.code, code::WRONG_STATE);
}

#[test]
fn a_later_decision_revokes_approval_but_a_comment_does_not() {
    let (mut rig, story) = setup();
    submit(
        &mut rig,
        &story,
        b"reviewer",
        Verdict::Approve,
        Some(story.root.clone()),
    );
    submit(
        &mut rig,
        &story,
        b"reviewer",
        Verdict::RequestChanges,
        Some(story.root.clone()),
    );
    rig.refused(&merge(&story, false, Some(1)));
    submit(
        &mut rig,
        &story,
        b"reviewer",
        Verdict::Approve,
        Some(story.root.clone()),
    );
    submit(
        &mut rig,
        &story,
        b"reviewer",
        Verdict::Comment,
        Some(story.root.clone()),
    );
    rig.execute(&merge(&story, false, Some(1))).unwrap();
}

#[test]
fn repository_opt_in_is_owned_and_readable_and_can_be_disabled() {
    let (mut rig, story) = setup();
    let query = Query::ReviewRequired { repo: REPO.into() };
    assert!(matches!(
        abi::decode::<Reply>(&rig.query(&query).unwrap()).unwrap(),
        Reply::ReviewRequired { required: true, .. }
    ));
    rig.actor = b"reviewer".to_vec();
    rig.refused(&Op::RequireReview {
        repo: REPO.into(),
        required: false,
    });
    rig.actor = TESTER.to_vec();
    rig.execute(&Op::RequireReview {
        repo: REPO.into(),
        required: false,
    })
    .unwrap();
    rig.execute(&merge(&story, false, None)).unwrap();
}

#[test]
fn source_and_target_movement_keep_the_existing_cas_refusal() {
    for raw in [false, true] {
        for move_source in [false, true] {
            let (mut rig, story) = setup();
            submit(
                &mut rig,
                &story,
                b"reviewer",
                Verdict::Approve,
                Some(story.root.clone()),
            );
            let (branch, previous) = if move_source {
                ("refs/heads/feature", &story.feature)
            } else {
                ("refs/heads/main", &story.root)
            };
            let settings = Settings {
                allow_force: true,
                ..Settings::default()
            };
            rig.execute(&Op::Configure {
                repo: REPO.into(),
                settings,
            })
            .unwrap();
            rig.execute(&Op::Push {
                repo: REPO.into(),
                request: push_request(&[(
                    Oid::from_hex(Hash::Sha1, previous).unwrap(),
                    Oid::from_hex(Hash::Sha1, &story.clean).unwrap(),
                    branch,
                )]),
                pack: None,
            })
            .unwrap();
            let error = rig.refused(&merge(&story, raw, Some(1)));
            assert_eq!(error.code, code::STALE);
        }
    }
}

#[test]
fn review_requirement_followers_track_repository_creation_and_policy_changes() {
    use program::Reads;
    let sandbox = founded();
    let query = Query::ReviewRequired { repo: REPO.into() };
    assert_eq!(
        Forge::answer(&sandbox.reads(1), query.clone())
            .unwrap_err()
            .code,
        code::NOT_FOUND
    );
    create(&sandbox, REPO, HashKind::Sha1);
    let answer: Reply =
        abi::decode(&Forge::answer(&sandbox.reads(1), query.clone()).unwrap()).unwrap();
    assert!(matches!(
        answer,
        Reply::ReviewRequired {
            required: false,
            ..
        }
    ));
    let repo_key = store::Map::<String, forge::Repo>::new("p/").key(&REPO.to_owned());
    let policy_key = store::Set::<String>::new("review-required/").key(&REPO.to_owned());
    assert!(query.touched_by(forge::PROGRAM, &[repo_key]));
    assert!(query.touched_by(forge::PROGRAM, &[policy_key]));
}
