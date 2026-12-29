//! What forge tells the notifications role: the accounts a change still asks to review it, read
//! back as the notices attribution, seated at the role, holds for them, by its events and its walk.
use crate::common;
use attribution::Notice;
use common::story::*;
use common::*;
use forge::{OpReply, Verdict};
use gitcore::{Hash, Oid};
use identity_contract::Profile;
use identity_contract::mock::Profiles as _;
use notifications_trait::Strength;
use notifier_trait::Reason;
use program::{Error, ExecCtx, Program, QueryCtx, invalid};

const SEAT: &str = "notices";

struct Broken;

impl Program for Broken {
    const NAME: &'static str = SEAT;
    type Op = ();
    type Query = ();
    type Reply = ();
    const IMPLEMENTS: Option<program::implements::Implements> =
        Some(program::implements!(Broken: notifications_trait));

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl notifications_trait::Notifications for Broken {
    fn report(_: &ExecCtx, _: Vec<notifications_trait::Report>) -> Result<(), Error> {
        Err(invalid("this program takes no report"))
    }

    fn concerned(
        _: &QueryCtx,
        _: notifier_trait::Object,
    ) -> Result<Vec<notifications_trait::Relation>, Error> {
        Ok(Vec::new())
    }
}

fn rig() -> Rig {
    seating::<attribution::Attribution>()
}

fn seating<P: Program>() -> Rig {
    let roles = MockHost::roles_with(notifications_trait::NAME, SEAT);
    let mut sandbox = MemorySandbox::with_roles(roles);
    sandbox.chain.seat::<P>(SEAT);
    let reviewer = Profile {
        number: 2,
        name: "Reviewer".into(),
        kind: identity_contract::Kind::User,
    };
    sandbox.chain.profile(reviewer);
    Rig::start_on(sandbox, bounds(), HashKind::Sha1)
}

fn noticed(rig: &Rig, account: u64) -> Vec<(String, Reason, Strength)> {
    let asked = attribution::Query::LiveNotices {
        recipient: account,
        page: attribution::PageRequest::first(8),
    };
    let held = rig.sandbox.chain.query(SEAT, &asked).unwrap();
    let attribution::Reply::Notices(page) = held else {
        panic!("LiveNotices answers Notices");
    };
    let told = |notice: Notice| {
        let change = notice.change;
        (
            change.source.object.id().to_owned(),
            change.reason,
            notice.strength,
        )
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

#[test]
fn a_change_in_an_accounts_space_opens_and_closes_with_no_notice_held_for_it() {
    let mut rig = rig();
    let story = Story::pushed(&mut rig);
    let spaced = "~1/notes";
    let create = Op::Create {
        repo: spaced.into(),
        hash: HashKind::Sha1,
    };
    rig.execute(&create).unwrap();
    let objects = pack_of(&story.objects, &all_ids(&story.objects));
    let pack = held_blob(&rig.sandbox, forge::PACK_KIND, &objects);
    let absent = Oid::Sha1([0; 20]);
    let at = |hex: &str| Oid::from_hex(Hash::Sha1, hex.as_bytes()).unwrap();
    let branches = [
        (absent, at(&story.root), "refs/heads/main"),
        (absent, at(&story.feature), "refs/heads/feature"),
    ];
    let push = Op::Push {
        repo: spaced.into(),
        request: push_request(&branches),
        pack: Some(pack),
    };
    rig.execute(&push).unwrap();
    let mut open = story.open("Feature");
    if let Op::ChangeOpen { repo, .. } = &mut open {
        *repo = spaced.into();
    }
    let n = opened(&mut rig, &open);
    assert!(noticed(&rig, 2).is_empty());
    let close = Op::ChangeClose {
        repo: spaced.into(),
        n,
    };
    rig.execute(&close).unwrap();
}

#[test]
fn a_program_at_the_role_that_refuses_every_question_stops_no_change() {
    let mut rig = seating::<Broken>();
    let mut story = Story::pushed(&mut rig);
    let n = opened(&mut rig, &story.open("Feature"));
    reviewed(&mut rig, &story, Verdict::Approve);
    story.push_follow_up(&mut rig, "follow-up.txt", b"follow-up\n");
    walk(&mut rig);
    rig.execute(&Op::ChangeClose {
        repo: REPO.into(),
        n,
    })
    .unwrap();
}

fn walk(rig: &mut Rig) {
    let is_walk = |key: &[u8]| key.starts_with(b"moves/");
    let mut host = rig.sandbox.forge.borrow_mut();
    host.state.retain(|key, _| !is_walk(key));
    drop(host);
    for _ in 0..12 {
        rig.execute(&Op::CarryOn).unwrap();
    }
}

#[test]
fn the_walk_tells_what_the_role_does_not_hold_and_nothing_twice() {
    let mut rig = rig();
    let story = Story::pushed(&mut rig);
    let n = opened(&mut rig, &story.open("Feature"));
    let review = Reason::Defined(forge::REVIEW.into());
    let asked = vec![(format!("{REPO}:{n}"), review, Strength::Alert)];
    walk(&mut rig);
    assert_eq!(noticed(&rig, 2), asked, "told once, by the event");
}

#[test]
fn a_network_that_seats_no_program_at_the_role_walks_nothing() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    opened(&mut rig, &story.open("Feature"));
    walk(&mut rig);
}

#[test]
fn an_upgrade_in_the_block_that_fills_the_role_walks_in_the_block_after() {
    let mut rig = rig();
    let story = Story::pushed(&mut rig);
    opened(&mut rig, &story.open("Feature"));
    let host = &rig.sandbox.forge;
    let is_walk = |key: &[u8]| key.starts_with(b"moves/");
    host.borrow_mut().state.retain(|key, _| !is_walk(key));
    let walks = || host.borrow().state.keys().any(|key| is_walk(key));
    let older = program::blob_id(HashKind::Sha256, "program", b"older").unwrap();
    let after = rig.sandbox.chain.env(forge::PROGRAM);
    let landing = Env {
        roles: MockHost::roles(),
        ..after.clone()
    };
    Forge::upgraded(program::Upgrade::new(host.exec(landing), older)).unwrap();
    assert!(!walks());
    Forge::upgraded(program::Upgrade::new(host.exec(after), older)).unwrap();
    assert!(walks());
}

#[test]
fn a_reviews_notice_says_who_asks_and_opens_the_change() {
    let mut rig = rig();
    let story = Story::pushed(&mut rig);
    let n = opened(&mut rig, &story.open("Feature"));
    let asked = attribution::Query::Worded { seq: 1 };
    let read = rig.sandbox.chain.query(SEAT, &asked).unwrap();
    let attribution::Reply::Worded(Some(worded)) = read else {
        panic!("Worded answers the notice");
    };
    let words = worded.words.unwrap();
    assert!(
        words.title.ends_with(" asks for your review"),
        "{}",
        words.title
    );
    assert_eq!(words.body, format!("{REPO} #{n}: Feature"));
    assert!(words.waits, "a review waits on its reviewer");
    let path = forge::change_path(REPO, n);
    let tail: Vec<&str> = path.iter().map(String::as_str).collect();
    assert_eq!(words.link, ducklink::path(forge::PROGRAM, &tail));
}
