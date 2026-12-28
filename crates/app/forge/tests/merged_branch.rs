//! A merge that lands a change deletes the change's source branch, whichever op lands it, and
//! keeps a branch that is protected or that another open change has as its source or target.

use crate::common;
use common::story::*;
use common::*;
use forge::Revision;

const MAIN: &str = "refs/heads/main";
const FEATURE: &str = "refs/heads/feature";

fn opened() -> (Rig, Story) {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Feature")).unwrap();
    (rig, story)
}

fn open(rig: &mut Rig, from: Revision, into: &str) {
    rig.execute(&Op::ChangeOpen {
        repo: REPO.into(),
        from,
        into: into.as_bytes().to_vec(),
        title: "Another change".into(),
        body: String::new(),
        reviewers: Vec::new(),
    })
    .unwrap();
}

fn squash(story: &Story, from: Revision, change: Option<u64>) -> Op {
    Op::SquashMerge {
        repo: REPO.into(),
        into: MAIN.as_bytes().to_vec(),
        from,
        expected_into: story.root.clone(),
        expected_from: story.feature.clone(),
        message: Some("Land the feature".into()),
        change,
    }
}

fn landing_ops(story: &Story) -> [Op; 3] {
    [
        squash(story, reference("feature"), Some(1)),
        Op::Merge {
            repo: REPO.into(),
            into: MAIN.as_bytes().to_vec(),
            from: reference("feature"),
            expected_into: story.root.clone(),
            expected_from: story.feature.clone(),
            result: story.feature.clone(),
            change: Some(1),
        },
        Op::MergeAsk {
            repo: REPO.into(),
            n: 1,
            expected_from: story.feature.clone(),
        },
    ]
}

fn holds(rig: &Rig, branch: &str) -> bool {
    refs_of(&rig.sandbox, REPO).contains_key(branch)
}

fn refs_count(rig: &Rig) -> u64 {
    let ctx = rig.sandbox.reads(rig.height);
    let repo = forge::tables::REPOS.get(&ctx, &REPO.to_owned()).unwrap();
    repo.unwrap().refs_count
}

#[test]
fn each_op_that_lands_a_change_deletes_its_branch_and_the_change_still_reads() {
    let (_, story) = opened();
    for op in landing_ops(&story) {
        let (mut rig, _) = opened();
        let before = refs_count(&rig);
        rig.execute(&op).unwrap();
        assert!(!holds(&rig, FEATURE), "{op:?}");
        assert!(holds(&rig, MAIN), "{op:?}");
        assert_eq!(refs_count(&rig), before - 1, "{op:?}");
        let reply = abi::decode(&rig.query(&change(1)).unwrap()).unwrap();
        let Reply::Change {
            change,
            source_head,
            ..
        } = reply
        else {
            panic!("{reply:?}");
        };
        assert_eq!(change.state, forge::ChangeState::Merged);
        assert_eq!(source_head, change.merge_oid);
    }
}

#[test]
fn a_protected_branch_stays() {
    let (mut rig, story) = opened();
    rig.execute(&Op::Protect {
        repo: REPO.into(),
        branch: FEATURE.as_bytes().to_vec(),
        protected: true,
    })
    .unwrap();
    rig.execute(&squash(&story, reference("feature"), Some(1)))
        .unwrap();
    assert!(holds(&rig, FEATURE));
}

#[test]
fn a_branch_another_open_change_has_as_its_source_or_target_stays() {
    let ends = [
        (reference("feature"), "refs/heads/clean"),
        (reference("clean"), FEATURE),
    ];
    for (from, into) in ends {
        let (mut rig, story) = opened();
        open(&mut rig, from, into);
        rig.execute(&squash(&story, reference("feature"), Some(1)))
            .unwrap();
        assert!(holds(&rig, FEATURE), "held by a change into {into}");
    }
}

#[test]
fn a_merge_naming_no_change_and_a_change_from_a_commit_delete_nothing() {
    let (mut rig, story) = opened();
    rig.execute(&squash(&story, reference("feature"), None))
        .unwrap();
    assert!(holds(&rig, FEATURE));
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    let commit = Revision::Oid(story.feature.clone());
    open(&mut rig, commit.clone(), MAIN);
    rig.execute(&squash(&story, commit, Some(1))).unwrap();
    assert!(holds(&rig, FEATURE));
}
