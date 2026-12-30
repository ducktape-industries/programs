//! A change is announced as approved once by the rule its merge is held to, however many review it,
//! and as approved no more once that rule holds no longer.
use crate::common;

use common::line::settle;
use common::story::*;
use common::*;
use forge::Verdict;
use program::Work;
use subscriptions_trait::Announced;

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

fn ask() -> Op {
    Op::TellApproval {
        repo: REPO.into(),
        n: 1,
    }
}

fn judged(rig: &mut Rig) -> Work {
    rig.sandbox.forge.borrow_mut().work = Work::default();
    rig.execute(&ask()).unwrap();
    rig.sandbox.forge.borrow().work
}

fn approved_at_each_of(commits: usize) -> (Rig, Story) {
    let (mut rig, mut story) = opened();
    for n in 0..commits {
        story.push_follow_up(&mut rig, &format!("z{n}.txt"), b"later\n");
        reviews(&mut rig, &story, b"reviewer", Verdict::Approve);
    }
    story.push_main_to_clean(&mut rig);
    (rig, story)
}

fn main_moves_on(rig: &mut Rig, story: &mut Story) -> String {
    let before = story.clean.clone();
    let after = story.push_branch(rig, "onward", &before, "x-onward.txt", b"onward\n");
    let [from, to] = [&before, &after].map(|id| Oid::from_hex(Hash::Sha1, id).unwrap());
    rig.execute(&Op::Push {
        repo: REPO.into(),
        request: push_request(&[(from, to, "refs/heads/main")]),
        pack: None,
    })
    .unwrap();
    after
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
    let ask = ask();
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

#[test]
fn an_approval_stands_beneath_clean_merges_of_the_target_and_falls_with_one_that_adds_a_line() {
    let own: &[(&str, &[u8])] = &[("zz-own.txt", b"own\n")];
    for (first_adds, told_in_all) in [
        (&[][..], &["approved"][..]),
        (own, &["approved", "unapproved"][..]),
    ] {
        let (mut rig, mut story) = approved_at_each_of(1);
        let main = story.clean.clone();
        story.push_merge(&mut rig, &main, first_adds);
        let main = main_moves_on(&mut rig, &mut story);
        story.push_merge(&mut rig, &main, &[]);
        settle(&mut rig);
        assert_eq!(told(&rig), told_in_all);
    }
}

#[test]
fn no_merge_is_made_again_where_no_approval_stands_beneath_the_head() {
    let (mut rig, mut story) = approved_at_each_of(6);
    story.push_follow_up(&mut rig, "zz-unread.txt", b"unread\n");
    let main = story.clean.clone();
    story.push_merge(&mut rig, &main, &[]);
    settle(&mut rig);
    let work = judged(&mut rig);
    assert_eq!((work.blob_gets, work.blob_reads), (0, 0), "{work:?}");
}

#[test]
fn a_merge_above_the_approvals_is_made_again_once_however_many_they_are() {
    let [one, many] = [1, 6].map(|approvals| {
        let (mut rig, mut story) = approved_at_each_of(approvals);
        let main = story.clean.clone();
        story.push_merge(&mut rig, &main, &[("zz-own.txt", b"own\n")]);
        settle(&mut rig);
        let work = judged(&mut rig);
        (work.blob_gets, work.blob_reads)
    });
    assert_ne!(one, (0, 0));
    assert_eq!(one, many);
}
