//! What forge tells the notifications role: the accounts a change still asks to review it, read
//! back as the notices attribution, seated at the role, holds for them, by its events and its walk.
mod common;
use common::story::*;
use common::*;
use forge::{OpReply, Verdict};
use identity_contract::Profile;
use identity_contract::mock::Profiles as _;
use notifications_contract::{Notice, Reason, Strength};

const SEAT: &str = "notices";

fn rig() -> Rig {
    let roles = MockHost::roles_with(notifications_contract::ROLE, SEAT);
    let mut sandbox = MemorySandbox::with_roles(roles);
    sandbox.chain.seat::<attribution::Attribution>(SEAT);
    let reviewer = Profile {
        number: 2,
        name: "Reviewer".into(),
        kind: identity_contract::Kind::User,
    };
    sandbox.chain.profile(reviewer);
    Rig::start_on(sandbox, bounds(), HashKind::Sha1)
}

fn noticed(rig: &Rig, account: u64) -> Vec<(String, Reason, Strength)> {
    let asked = notifications_contract::Query::LiveNotices {
        recipient: account,
        page: notifications_contract::PageRequest::first(8),
    };
    let held = rig.sandbox.chain.query(SEAT, &asked).unwrap();
    let notifications_contract::Reply::Notices(page) = held else {
        panic!("LiveNotices answers Notices");
    };
    let told = |notice: Notice| {
        let change = notice.change;
        (change.source.object.id, change.reason, notice.strength)
    };
    page.items.into_iter().map(told).collect()
}

fn opened(rig: &mut Rig, op: &Op) -> u64 {
    let OpReply::Change { n, .. } = abi::decode(&rig.execute(op).unwrap()).unwrap() else {
        panic!("ChangeOpen answers the change");
    };
    n
}

fn reviewed(rig: &mut Rig, story: &Story, verdict: Verdict) {
    rig.actor = b"reviewer".to_vec();
    rig.execute(&review(&story.feature, &story.root, verdict))
        .unwrap();
    rig.actor = TESTER.to_vec();
}

#[test]
fn a_reviewer_is_told_while_asked_at_the_head_and_no_more_once_it_is_reviewed_or_closed() {
    let mut rig = rig();
    let mut story = Story::pushed(&mut rig);
    let n = opened(&mut rig, &story.open("Feature"));
    let review = Reason::Defined(forge::REVIEW.into());
    let asked = vec![(format!("{REPO}:{n}"), review, Strength::Alert)];
    assert_eq!(noticed(&rig, 2), asked);
    assert!(noticed(&rig, 1).is_empty(), "its author is asked nothing");
    reviewed(&mut rig, &story, Verdict::Comment);
    assert!(noticed(&rig, 2).is_empty(), "reviewed at the head");
    story.push_follow_up(&mut rig, "follow-up.txt", b"follow-up\n");
    assert_eq!(noticed(&rig, 2), asked, "the head moved");
    rig.execute(&Op::ChangeClose {
        repo: REPO.into(),
        n,
    })
    .unwrap();
    assert!(noticed(&rig, 2).is_empty(), "closed");
}

fn walked(rig: &mut Rig) -> Option<Vec<u8>> {
    let walk = Op::TellReviews {
        after: None,
        limit: 8,
    };
    abi::decode(&rig.execute(&walk).unwrap()).unwrap()
}

#[test]
fn the_walk_tells_what_the_role_does_not_hold_and_nothing_twice() {
    let mut rig = rig();
    let story = Story::pushed(&mut rig);
    let n = opened(&mut rig, &story.open("Feature"));
    let review = Reason::Defined(forge::REVIEW.into());
    let asked = vec![(format!("{REPO}:{n}"), review, Strength::Alert)];
    assert_eq!(walked(&mut rig), None, "one page holds every change");
    assert_eq!(noticed(&rig, 2), asked, "told once, by the event");
}

#[test]
fn a_network_that_seats_no_program_at_the_role_walks_nothing() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    opened(&mut rig, &story.open("Feature"));
    assert_eq!(walked(&mut rig), None);
}
