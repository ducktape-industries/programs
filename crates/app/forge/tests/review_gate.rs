use crate::common;
use common::line::asks_a_review;
use common::story::*;
use common::*;
use forge::{MergeWay, ReviewDraft, Verdict};

fn setup() -> (Rig, Story) {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Reviewed delivery")).unwrap();
    asks_a_review(&mut rig, true);
    (rig, story)
}

fn past_the_rule(rig: &mut Rig, push: impl FnOnce(&mut Rig)) {
    asks_a_review(rig, false);
    push(rig);
    asks_a_review(rig, true);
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
            result: story.feature.clone(),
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
        let refused = rig.refused(&merge(&story, raw, Some(1)));
        let reviewer = rig.principal(b"reviewer").account().unwrap();
        let waits_for = format!("account {reviewer}");
        assert!(refused.message.contains(&waits_for), "{refused:?}");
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
fn a_change_stands_blocked_until_the_review_its_merge_asks_for() {
    let (mut rig, story) = setup();
    assert!(merge_standing(&rig, 1).review_required);
    let why = merge_blocked(&rig, 1);
    assert!(why.contains("merges only reviewed changes"), "{why}");
    submit(
        &mut rig,
        &story,
        b"reviewer",
        Verdict::Approve,
        Some(story.root.clone()),
    );
    assert_eq!(
        merge_standing(&rig, 1).way,
        MergeWay::Merge {
            expected_into: story.root.clone(),
            expected_from: story.feature.clone(),
            result: story.feature.clone(),
        }
    );
}

#[test]
fn an_approval_holds_after_the_target_moves() {
    for raw in [false, true] {
        let (mut rig, mut story) = setup();
        submit(
            &mut rig,
            &story,
            b"reviewer",
            Verdict::Approve,
            Some(story.root.clone()),
        );
        let clean = story.clean.clone();
        let on_clean = story.push_branch(&mut rig, "result", &clean, "result.txt", b"result\n");
        past_the_rule(&mut rig, |rig| story.push_main_to_clean(rig));
        let error = rig.refused(&merge(&story, raw, Some(1)));
        assert_eq!(error.code, code::STALE);
        let mut merge = merge_onto(&story, raw, Some(1), &clean);
        if !raw {
            rig.execute(&merge).unwrap();
            continue;
        }
        let drops_what_landed = rig.refused(&merge);
        assert_eq!(drops_what_landed.code, code::WRONG_STATE);
        assert!(drops_what_landed.message.contains("would drop"));
        if let Op::Merge { result, .. } = &mut merge {
            *result = on_clean;
        }
        let nobody_read_it = rig.refused(&merge);
        assert_eq!(nobody_read_it.code, code::WRONG_STATE);
        let why = "is not the source they approved";
        assert!(nobody_read_it.message.contains(why), "{nobody_read_it:?}");
        asks_a_review(&mut rig, false);
        rig.execute(&merge).unwrap();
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
    past_the_rule(rig, |rig| story.push_main_to_clean(rig));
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
    asks_a_review(&mut rig, false);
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
            let moves = Op::Push {
                repo: REPO.into(),
                request: push_request(&[(
                    Oid::from_hex(Hash::Sha1, previous).unwrap(),
                    Oid::from_hex(Hash::Sha1, &story.clean).unwrap(),
                    branch,
                )]),
                pack: None,
            };
            past_the_rule(&mut rig, |rig| drop(rig.execute(&moves).unwrap()));
            let error = rig.refused(&merge(&story, raw, Some(1)));
            assert_eq!(error.code, code::STALE);
        }
    }
}

#[test]
fn a_merge_that_waits_for_a_review_gives_the_op_its_reviewer_signs() {
    let (mut rig, story) = setup();
    submit(&mut rig, &story, b"talker", Verdict::Approve, None);

    let refused = rig.refused(&merge(&story, false, Some(1))).message;

    let source = &story.feature;
    let approve = format!(
        r#"{{"review_submit": {{"repo": "{REPO}", "n": 1, "review": {{"commit_oid": "{source}", "base_oid": null, "verdict": "approve", "body": "", "comments": []}}}}}}"#
    );
    assert!(refused.contains(&approve), "{refused}");
    assert!(refused.contains("account 2"), "{refused}");
}

#[test]
fn a_change_pointed_back_at_a_head_its_reviewer_approved_stands_approved() {
    for (later, lands) in [(Verdict::Approve, true), (Verdict::RequestChanges, false)] {
        let (mut rig, mut story) = setup();
        let approved = story.feature.clone();
        let root = Some(story.root.clone());
        submit(
            &mut rig,
            &story,
            b"reviewer",
            Verdict::Approve,
            root.clone(),
        );
        story.push_follow_up(&mut rig, "later.txt", b"later\n");
        submit(&mut rig, &story, b"reviewer", later, root);
        let from = forge::Revision::Oid(approved.clone());
        rig.execute(&Op::ChangeRepoint {
            repo: REPO.into(),
            n: 1,
            from: from.clone(),
        })
        .unwrap();
        let mut op = squash_from(&approved, &story.root);
        if let Op::SquashMerge { from: source, .. } = &mut op {
            *source = from;
        }
        match lands {
            true => drop(rig.execute(&op).unwrap()),
            false => assert_eq!(rig.refused(&op).code, code::WRONG_STATE),
        }
    }
}
