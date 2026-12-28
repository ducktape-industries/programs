//! A change is announced as approved once by the rule its merge is held to, however many review it,
//! and as approved no more once that rule holds no longer.
use crate::common;

use common::line::settle;
use common::story::*;
use common::*;
use forge::Verdict;
use subscriptions_contract::Announced;

fn opened() -> (Rig, Story) {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Reviewed delivery")).unwrap();
    (rig, story)
}

fn reviews(rig: &mut Rig, story: &Story, reviewer: &[u8], verdict: Verdict) {
    rig.actor = reviewer.to_vec();
    rig.execute(&review(&story.feature, &story.root, verdict))
        .unwrap();
    rig.actor = TESTER.to_vec();
    settle(rig);
}

fn approvals(rig: &Rig) -> Vec<Announced> {
    let said = rig.sandbox.announced().into_iter();
    said.filter(|said| said.kind.ends_with("approved"))
        .collect()
}

fn told(rig: &Rig) -> Vec<String> {
    approvals(rig).into_iter().map(|said| said.kind).collect()
}

#[test]
fn a_change_is_approved_by_a_reviewer_it_names_and_told_so_once() {
    let (mut rig, story) = opened();
    reviews(&mut rig, &story, b"talker", Verdict::Approve);
    reviews(&mut rig, &story, TESTER, Verdict::Approve);
    assert!(told(&rig).is_empty(), "neither is asked to review it");
    reviews(&mut rig, &story, b"reviewer", Verdict::Approve);
    reviews(&mut rig, &story, b"reviewer", Verdict::Comment);
    reviews(&mut rig, &story, b"reviewer", Verdict::Approve);
    let said = approvals(&rig);
    let [approved] = said.as_slice() else {
        panic!("{said:?}");
    };
    let change = ducklink::path(forge::PROGRAM, &[REPO, "change", "1"]).unwrap();
    assert_eq!(approved.kind, "approved");
    assert_eq!(approved.addresses, [change]);
    assert_eq!(approved.by, None);
    let calls_nobody = !approved.settles && !approved.asks && !approved.closed;
    assert!(calls_nobody, "the review itself was told already");
}

#[test]
fn a_change_is_approved_no_more_after_a_push_or_a_verdict_against_it() {
    let (mut rig, mut story) = opened();
    reviews(&mut rig, &story, b"reviewer", Verdict::Approve);
    story.push_follow_up(&mut rig, "later.txt", b"later\n");
    settle(&mut rig);
    assert_eq!(told(&rig), ["approved", "unapproved"]);
    reviews(&mut rig, &story, b"reviewer", Verdict::Approve);
    reviews(&mut rig, &story, b"reviewer", Verdict::RequestChanges);
    let all = ["approved", "unapproved", "approved", "unapproved"];
    assert_eq!(told(&rig), all);
}

#[test]
fn a_change_is_judged_anew_as_it_goes_into_another_branch() {
    let (mut rig, mut story) = opened();
    reviews(&mut rig, &story, b"reviewer", Verdict::Approve);
    story.push_main_to_clean(&mut rig);
    let main = story.clean.clone();
    story.push_merge(&mut rig, &main, &[]);
    settle(&mut rig);
    assert_eq!(told(&rig), ["approved"], "it only took its target in");
    let (into_main, into_another) = (b"refs/heads/main", b"refs/heads/conflict");
    let alone = Op::ChangeRetarget {
        repo: REPO.into(),
        n: 1,
        into: into_another.to_vec(),
    };
    rig.execute(&alone).unwrap();
    settle(&mut rig);
    assert_eq!(told(&rig), ["approved", "unapproved"]);
    let with_the_branch = Op::Retarget {
        repo: REPO.into(),
        from: into_another.to_vec(),
        into: into_main.to_vec(),
        after: None,
        limit: 10,
    };
    rig.execute(&with_the_branch).unwrap();
    settle(&mut rig);
    assert_eq!(told(&rig), ["approved", "unapproved", "approved"]);
}

#[test]
fn anyone_may_ask_and_nothing_is_told_where_nothing_moved_or_the_change_is_over() {
    let (mut rig, story) = opened();
    let ask = Op::TellApproval {
        repo: REPO.into(),
        n: 1,
    };
    reviews(&mut rig, &story, b"reviewer", Verdict::Approve);
    rig.actor = b"talker".to_vec();
    rig.execute(&ask).unwrap();
    rig.actor = TESTER.to_vec();
    let close = Op::ChangeClose {
        repo: REPO.into(),
        n: 1,
    };
    rig.execute(&close).unwrap();
    rig.execute(&ask).unwrap();
    assert_eq!(told(&rig), ["approved"]);
}
