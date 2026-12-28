//! Sidebar's notifier against a fake host: attribution's changes and their words as scripted
//! answers, and a device store that outlives its runs.
use super::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use abi::open::Open;
use attribution::{Actor, Attribution, Cause, Object, Reason, Source, Told};
use conversations::Conversations;
use view::methods::{
    HostSession, Hosted, NoticeOfChange, Query as Ask, Session, StoreGet, StoreSet,
};
use view::testing::TestNotifier;

use NoticeNews::{New, Past, Received};

const READER: u64 = 7;
const CHAIN: &str = "testnet#0a1b2c3d";

fn session() -> Session {
    Session {
        signer: "0102".into(),
        account: Some(READER),
        connected: true,
        chain_id: CHAIN.into(),
        ..Session::default()
    }
}

fn mention(seq: u64, actor: Actor, kind: Kind) -> Change {
    Change {
        seq,
        source: Source {
            program: conversations::PROGRAM.into(),
            object: Object::new(conversations::attributed::MESSAGE, format!("m{seq}")).unwrap(),
        },
        revision: 0,
        recipient: READER,
        reason: Reason::Mention,
        kind,
        detail: Vec::new(),
        actor,
        cause: Cause::Direct,
        height: seq,
    }
}

fn in_thread(seq: u64) -> Change {
    Change {
        reason: Reason::Defined(conversations::attributed::THREAD.into()),
        ..mention(seq, Actor::Account(8), Kind::Added)
    }
}

fn block_mention(seq: u64) -> Change {
    Change {
        source: Source {
            program: PAGES.into(),
            object: Object::new("block", "31.5").unwrap(),
        },
        ..mention(seq, Actor::Account(8), Kind::Added)
    }
}

const PAGES: &str = "ducktape-industries/pages";

fn assigned(seq: u64) -> Change {
    Change {
        source: Source {
            program: "ducktape-industries/task".into(),
            object: Object::new("task", "1169").unwrap(),
        },
        reason: Reason::Assignment,
        ..mention(seq, Actor::Account(17), Kind::Added)
    }
}

const CODE: &str = "someones/code";
const CALLS: &str = "someones/calls";
const RELEASES: &str = "someones/releases";

fn review_asked(seq: u64) -> Change {
    Change {
        source: Source {
            program: CODE.into(),
            object: Object::new("change", "programs:1971").unwrap(),
        },
        reason: Reason::Defined("review".into()),
        ..mention(seq, Actor::Account(8), Kind::Added)
    }
}

fn rung(seq: u64) -> Change {
    Change {
        source: Source {
            program: CALLS.into(),
            object: Object::new("ask", "c1:7").unwrap(),
        },
        reason: Reason::Defined("ring".into()),
        ..mention(seq, Actor::Account(8), Kind::Added)
    }
}

#[derive(Clone, Default)]
struct World {
    live: Rc<RefCell<Vec<Change>>>,
    changes: Rc<RefCell<BTreeMap<u64, Change>>>,
    strengths: Rc<RefCell<BTreeMap<u64, Strength>>>,
    kept: Rc<RefCell<BTreeMap<String, Vec<u8>>>>,
    down: Rc<Cell<bool>>,
    refused: Rc<RefCell<BTreeMap<String, &'static str>>>,
    height: Rc<Cell<u64>>,
    received: Rc<Cell<Option<u64>>>,
    taken_back: Rc<RefCell<BTreeSet<u64>>>,
    made_after_head: Rc<RefCell<BTreeSet<u64>>>,
    words_held: Rc<Cell<bool>>,
    threads: Rc<RefCell<BTreeMap<String, u64>>>,
}

impl World {
    fn notifier(&self) -> TestNotifier<SidebarNotices> {
        let notifier = TestNotifier::new();
        let host = notifier.host();
        let kept = self.kept.clone();
        host.handle::<StoreGet>(move |key| Ok(kept.borrow().get(&key).cloned()));
        let kept = self.kept.clone();
        host.handle::<StoreSet>(move |(key, value)| {
            match value {
                Some(value) => kept.borrow_mut().insert(key, value),
                None => kept.borrow_mut().remove(&key),
            };
            Ok(())
        });
        let world = self.clone();
        let answered = move |query| match query {
            attribution::Query::Head => {
                let (changes, live) = (world.changes.borrow(), world.live.borrow());
                let after = world.made_after_head.borrow();
                let made = changes
                    .keys()
                    .copied()
                    .chain(live.iter().map(|change| change.seq));
                let by_then = made.filter(|seq| !after.contains(seq));
                Ok(attribution::Reply::Head(by_then.max().unwrap_or(0)))
            }
            attribution::Query::LiveNotices { .. } => {
                let mut newest_first = world.live.borrow().clone();
                newest_first.sort_by_key(|change| std::cmp::Reverse(change.seq));
                let items = newest_first.into_iter().map(|change| world.told(change));
                Ok(attribution::Reply::Notices(PageResponse {
                    height: 1,
                    items: items.collect(),
                    next: None,
                }))
            }
            attribution::Query::Notices { .. } if world.down.get() => Err(away()),
            attribution::Query::Notices { after, .. } => {
                let changes = world.changes.borrow();
                let newer = changes.range(after + 1..);
                let newer = newer.map(|(_, change)| world.told(change.clone()));
                Ok(attribution::Reply::Notices(PageResponse {
                    height: world.height.get(),
                    items: newer.collect(),
                    next: None,
                }))
            }
            attribution::Query::Received { .. } => {
                Ok(attribution::Reply::Received(world.received.get()))
            }
            attribution::Query::Standing { seqs, .. } => {
                let (changes, live) = (world.changes.borrow(), world.live.borrow());
                let taken_back = world.taken_back.borrow();
                let added = |seq: &u64| {
                    let change = changes.get(seq);
                    change.is_some_and(|change| matches!(change.kind, Kind::Added))
                };
                let listed = |seq: &u64| live.iter().any(|change| change.seq == *seq);
                let stands = |seq: &u64| (added(seq) || listed(seq)) && !taken_back.contains(seq);
                let standing = seqs.into_iter().filter(stands);
                Ok(attribution::Reply::Standing(standing.collect()))
            }
            attribution::Query::Told { seq } => {
                let changes = world.changes.borrow();
                let live = world.live.borrow();
                let live = || live.iter().find(|change| change.seq == seq);
                let change = changes.get(&seq).or_else(live).cloned();
                let change = change.expect("a change the notifier read");
                if let Some(code) = world.refused.borrow().get(change.source.object.id()) {
                    return Err(view::host::Error::new(*code, "kept to its readers"));
                }
                let told = Told::from(attribution::Worded {
                    words: Some(words(&change)),
                    stands: true,
                    ends: None,
                    notice: world.told(change),
                });
                Ok(attribution::Reply::Told(Some(Open::from(told))))
            }
            other => panic!("the notifier asked attribution {other:?}"),
        };
        let words_held = self.words_held.clone();
        host.handle_or_hold::<Ask<Attribution>>(move |query| {
            let held = words_held.get() && matches!(query, attribution::Query::Told { .. });
            (!held).then(|| answered(query))
        });
        let threads = self.threads.clone();
        host.handle::<Ask<Conversations>>(move |query| match query {
            conversations::Query::MessageById { message_id } => {
                let mut row = conversations::MsgRow::by(conversations::Principal::Account(8));
                row.thread = threads.borrow().get(&message_id).copied();
                row.message_id = message_id;
                Ok(conversations::Reply::Message(Some(row)))
            }
            other => panic!("the notifier asked conversations {other:?}"),
        });
        notifier
    }

    fn heard(&self, change: Change) {
        self.changes.borrow_mut().insert(change.seq, change);
    }

    fn makes(&self, cx: &mut TestNotifier<SidebarNotices>, change: Change) {
        self.height.set(change.height);
        self.heard(change);
        cx.host().stand::<Attribution>().moved();
        cx.run_until_parked();
    }

    fn told(&self, change: Change) -> Notice {
        let strength = self.strengths.borrow().get(&change.seq).copied();
        let strength = strength.unwrap_or(Strength::Alert);
        Notice { change, strength }
    }
}

fn words(change: &Change) -> Words {
    let object = &change.source.object;
    let (program, item, title) = match object.kind() {
        conversations::attributed::MESSAGE => ("chat", "engineering", "engineering"),
        "block" => (PAGES, "31", "Notifications"),
        _ => (change.source.program.as_str(), object.id(), "Notifications"),
    };
    Words {
        title: title.into(),
        body: change.reason.said(),
        link: Some(format!("@{}/{}", change.source.program, object.id())),
        filed: (program != RELEASES).then(|| Filed {
            program: program.into(),
            item: item.into(),
            title: title.into(),
            conversation: None,
        }),
        leave: (program == CALLS).then(|| format!("@{CALLS}/call/c1/leave")),
        waits: program == CODE,
    }
}

fn started(world: &World) -> TestNotifier<SidebarNotices> {
    let mut cx = world.notifier();
    let sessions = cx.host().stream::<HostSession>();
    cx.start();
    sessions.send(session());
    cx.run_until_parked();
    cx
}

#[test]
fn a_first_run_logs_what_is_live_without_a_banner_and_keeps_where_it_read_to() {
    let world = World::default();
    world
        .live
        .borrow_mut()
        .extend([assigned(4), mention(6, Actor::Account(8), Kind::Added)]);
    let cx = started(&world);
    let posted = cx.host().requests::<NotifyFiled>();
    let seqs: Vec<u64> = posted.iter().map(|notice| notice.seq).collect();
    assert_eq!(seqs, [4, 6]);
    assert!(posted.iter().all(|notice| notice.news == Past));
    assert_eq!(
        world.kept.borrow().get(&since_key(READER)),
        Some(&borsh::to_vec(&6u64).unwrap())
    );
    assert!(
        !world.kept.borrow().contains_key(&shown_key(READER)),
        "a first run shows nothing, so it says nothing was shown"
    );
}

#[test]
fn a_first_run_reads_none_of_the_past_of_an_account_whose_notices_were_all_taken_back() {
    let world = World::default();
    for seq in [4, 5, 6] {
        world.heard(mention(seq, Actor::Account(8), Kind::Added));
        world.taken_back.borrow_mut().insert(seq);
    }
    let cx = started(&world);
    assert!(handed_seqs(&cx).is_empty());
    assert_eq!(
        world.kept.borrow().get(&since_key(READER)),
        Some(&borsh::to_vec(&6u64).unwrap())
    );
}

#[test]
fn a_notice_made_while_a_first_run_reads_is_new_and_told_once() {
    let world = World::default();
    let meanwhile = mention(7, Actor::Account(8), Kind::Added);
    world
        .live
        .borrow_mut()
        .extend([assigned(4), meanwhile.clone()]);
    world.heard(meanwhile);
    world.made_after_head.borrow_mut().insert(7);
    assert_eq!(raised(&started(&world)), [(4, Past), (7, New)]);
}

#[test]
fn a_notice_handed_to_the_host_moves_how_far_this_device_has_shown() {
    let world = World::default();
    world.live.borrow_mut().push(assigned(4));
    let mut cx = started(&world);
    world.makes(&mut cx, mention(5, Actor::Account(8), Kind::Added));
    assert_eq!(handed_seqs(&cx), [4, 5]);
    assert_eq!(
        world.kept.borrow().get(&shown_key(READER)),
        Some(&borsh::to_vec(&5u64).unwrap())
    );
}

#[test]
fn an_answer_in_a_thread_is_raised_where_the_record_alerts_the_reader_of_it_alone() {
    let world = World::default();
    world.live.borrow_mut().push(assigned(4));
    let mut cx = started(&world);
    world.strengths.borrow_mut().insert(5, Strength::Quiet);
    world.makes(&mut cx, in_thread(5));
    world.makes(&mut cx, in_thread(6));
    assert_eq!(
        raised(&cx),
        [(4, Past), (6, New)],
        "the second one the reader asked to be alerted of"
    );
}

fn away() -> view::host::Error {
    view::host::Error::new(refusal::NOT_CONNECTED, "the node is away")
}

fn taken_down(cx: &TestNotifier<SidebarNotices>) -> Vec<String> {
    let taken = cx.host().requests::<NotifyUnfiled>().into_iter();
    taken
        .map(|taken| {
            assert_eq!(taken.account, READER);
            taken.tag
        })
        .collect()
}

fn handed_seqs(cx: &TestNotifier<SidebarNotices>) -> Vec<u64> {
    let posted = cx.host().requests::<NotifyFiled>();
    posted.iter().map(|notice| notice.seq).collect()
}

#[test]
fn a_mention_is_filed_whole_with_its_words_its_link_and_the_thread_it_is_a_reply_in() {
    let world = World::default();
    world.threads.borrow_mut().insert("m5".into(), 12);
    world.live.borrow_mut().push(assigned(4));
    let mut cx = started(&world);
    world.makes(&mut cx, mention(5, Actor::Account(8), Kind::Added));
    let posted = cx.host().requests::<NotifyFiled>();
    let mention = posted.last().expect("the mention is posted");
    assert_eq!(mention.seq, 5);
    assert_eq!(mention.news, New);
    assert_eq!(mention.account, READER);
    assert_eq!(
        (mention.program.as_str(), mention.item.as_str()),
        ("chat", "engineering")
    );
    assert_eq!(mention.thread, Some(12));
    assert_eq!(mention.notice.body, "Mentioned you");
    let named = (mention.notice.tag.as_str(), mention.notice.link.as_str());
    let link = "duck://testnet-0a1b2c3d/@ducktape-industries/conversations/m5";
    assert_eq!(named, ("message/m5", link));
    assert_eq!(posted[0].thread, None);
}

fn raised_now(world: &World, change: Change) -> FiledNotice {
    let seq = change.seq;
    world.live.borrow_mut().push(assigned(4));
    let mut cx = started(world);
    world.makes(&mut cx, change);
    let last = cx.host().requests::<NotifyFiled>().pop();
    let last = last.expect("the change is handed on");
    assert_eq!(last.seq, seq);
    last
}

#[test]
fn a_ring_is_raised_as_a_call_and_carries_the_link_that_leaves_it() {
    let world = World::default();
    world.strengths.borrow_mut().insert(5, Strength::Ring);
    let ring = raised_now(&world, rung(5));
    assert_eq!(ring.news, New);
    assert_eq!(ring.notice.kind, NoticeKind::Call);
    let leave = "duck://testnet-0a1b2c3d/@someones/calls/call/c1/leave";
    assert_eq!(ring.notice.end_link, leave);
    assert!(!ring.notice.attention);
}

#[test]
fn what_waits_on_the_reader_alone_is_raised_so() {
    let review = raised_now(&World::default(), review_asked(5));
    assert_eq!(review.news, New);
    assert!(review.notice.attention);
    assert_eq!(review.notice.kind, NoticeKind::Notice);
    assert_eq!(review.notice.end_link, "");
}

#[test]
fn a_notice_filed_nowhere_is_raised_under_no_item() {
    let released = Change {
        source: Source {
            program: RELEASES.into(),
            object: Object::new("arrival", "3").unwrap(),
        },
        ..mention(5, Actor::Account(8), Kind::Added)
    };
    let raised = raised_now(&World::default(), released);
    assert_eq!(raised.news, New);
    assert_eq!((raised.item.as_str(), raised.title.as_str()), ("", ""));
    assert_eq!(raised.program, RELEASES);
}

#[test]
fn a_ring_that_still_stands_rings_whatever_another_device_received() {
    let first_run = World::default();
    first_run.strengths.borrow_mut().insert(5, Strength::Ring);
    first_run.live.borrow_mut().extend([assigned(4), rung(5)]);
    assert_eq!(raised(&started(&first_run)), [(4, Past), (5, New)]);

    let back = World::default();
    back.live.borrow_mut().push(assigned(4));
    drop(started(&back));
    back.strengths.borrow_mut().insert(5, Strength::Ring);
    back.strengths.borrow_mut().insert(6, Strength::Ring);
    back.heard(rung(5));
    back.heard(rung(6));
    back.taken_back.borrow_mut().insert(5);
    back.received.set(Some(9));
    assert_eq!(raised(&started(&back)), [(5, Past), (6, New)]);
}

#[test]
fn a_change_to_a_part_of_an_item_is_filed_under_its_place() {
    let world = World::default();
    world.live.borrow_mut().push(assigned(4));
    let mut cx = started(&world);
    world.makes(&mut cx, block_mention(5));
    let posted = cx.host().requests::<NotifyFiled>();
    let items: Vec<(u64, &str)> = (posted.iter())
        .map(|notice| (notice.seq, notice.item.as_str()))
        .collect();
    assert_eq!(items, [(4, "1169"), (5, "31")]);
}

#[test]
fn a_notice_is_filed_only_where_its_strength_tells_the_person() {
    let world = World::default();
    world.live.borrow_mut().push(assigned(4));
    let mut cx = started(&world);
    let requested = Change {
        reason: Reason::Defined("requester".into()),
        ..assigned(5)
    };
    let called_here = Change {
        reason: Reason::Defined(conversations::attributed::HERE.into()),
        ..mention(7, Actor::Account(8), Kind::Added)
    };
    let mut strengths = world.strengths.borrow_mut();
    strengths.insert(5, Strength::Quiet);
    strengths.insert(7, Strength::Present);
    drop(strengths);
    for change in [
        requested,
        mention(6, Actor::Account(8), Kind::Added),
        called_here,
    ] {
        world.makes(&mut cx, change);
    }
    let posted = cx.host().requests::<NotifyFiled>();
    let seqs: Vec<(u64, NoticeNews)> = posted
        .iter()
        .map(|notice| (notice.seq, notice.news))
        .collect();
    assert_eq!(
        seqs,
        [(4, Past), (6, New), (7, New)],
        "quiet is filed nowhere; alert, and present while followed, are new"
    );
}

#[test]
fn a_withdrawal_takes_back_what_was_filed_under_its_tag_whoever_made_it() {
    let world = World::default();
    world
        .live
        .borrow_mut()
        .push(mention(5, Actor::Account(8), Kind::Added));
    let mut cx = started(&world);
    world.makes(&mut cx, mention(9, Actor::Account(8), Kind::Withdrawn));
    world.makes(
        &mut cx,
        mention(10, Actor::Account(READER), Kind::Withdrawn),
    );
    assert_eq!(handed_seqs(&cx), [5]);
    assert_eq!(taken_down(&cx), ["message/m9", "message/m10"]);
}

#[test]
fn a_restart_catches_up_after_the_kept_change_withdrawals_included() {
    let world = World::default();
    world
        .live
        .borrow_mut()
        .push(mention(5, Actor::Account(8), Kind::Added));
    drop(started(&world));
    world.heard(mention(9, Actor::Account(8), Kind::Withdrawn));
    let here = Change {
        reason: Reason::Defined(conversations::attributed::HERE.into()),
        ..mention(11, Actor::Account(8), Kind::Added)
    };
    world.heard(here);
    world.strengths.borrow_mut().insert(11, Strength::Present);
    let requested = Change {
        reason: Reason::Defined("requester".into()),
        ..assigned(12)
    };
    world.heard(requested);
    world.strengths.borrow_mut().insert(12, Strength::Quiet);
    let cx = started(&world);
    assert!(handed_seqs(&cx).is_empty());
    assert_eq!(taken_down(&cx), ["message/m9"]);
}

fn raised(cx: &TestNotifier<SidebarNotices>) -> Vec<(u64, NoticeNews)> {
    let posted = cx.host().requests::<NotifyFiled>();
    posted
        .iter()
        .map(|notice| (notice.seq, notice.news))
        .collect()
}

#[test]
fn a_catch_up_raises_only_the_notices_that_still_stand() {
    let world = World::default();
    world.live.borrow_mut().push(assigned(4));
    drop(started(&world));
    world.heard(mention(6, Actor::Account(8), Kind::Added));
    world.heard(mention(7, Actor::Account(8), Kind::Added));
    world.heard(mention(8, Actor::Account(8), Kind::Withdrawn));
    world.taken_back.borrow_mut().insert(6);
    let cx = started(&world);
    assert_eq!(
        raised(&cx),
        [(6, Past), (7, New)],
        "a notice taken back while the device was away is filed read, then comes down"
    );
    assert_eq!(taken_down(&cx), ["message/m8"]);
}

#[test]
fn a_catch_up_raises_none_another_device_received_and_leaves_it_unread() {
    let world = World::default();
    world.live.borrow_mut().push(assigned(4));
    drop(started(&world));
    for seq in [6, 9] {
        world.heard(mention(seq, Actor::Account(8), Kind::Added));
    }
    world.received.set(Some(7));
    let cx = started(&world);
    assert_eq!(
        raised(&cx),
        [(6, Received), (9, New)],
        "that a device received through 7 says nothing of whether they looked"
    );
}

/// A run after one that read through 4, on a host that answers only `kinds`.
fn started_on(world: &World, kinds: &[&str]) -> TestNotifier<SidebarNotices> {
    let mut cx = world.notifier();
    let kinds: Vec<String> = kinds.iter().map(|kind| (*kind).to_owned()).collect();
    cx.host().handle::<HostMethods>(move |()| {
        Ok(Hosted {
            level: 0,
            kinds: kinds.clone(),
        })
    });
    let sessions = cx.host().stream::<HostSession>();
    cx.start();
    sessions.send(session());
    cx.run_until_parked();
    assert!(cx.host().requests::<NotifyFiled>().is_empty());
    assert!(cx.host().requests::<NotifyUnfiled>().is_empty());
    cx
}

fn away_since_4() -> World {
    let world = World::default();
    world.live.borrow_mut().push(assigned(4));
    drop(started(&world));
    for seq in [6, 9] {
        world.heard(mention(seq, Actor::Account(8), Kind::Added));
    }
    world.heard(mention(11, Actor::Account(8), Kind::Withdrawn));
    world.received.set(Some(7));
    world
}

#[test]
fn a_host_that_finds_by_itself_what_a_notice_opens_is_told_by_its_seq() {
    let world = away_since_4();
    let cx = started_on(&world, &[NotifyTold::KIND, NotifyChange::KIND]);
    let posted = cx.host().requests::<NotifyTold>();
    let told: Vec<(u64, NoticeNews)> = posted.iter().map(|told| (told.seq, told.news)).collect();
    assert_eq!(told, [(6, Received), (9, New), (11, Past)]);
    let named = |told: &NoticeTold| (told.notice.tag.clone(), told.notice.link.clone());
    assert!(posted.iter().all(|told| named(told) == Default::default()));
    assert_eq!(posted[1].notice.body, "Mentioned you");
    let bare = NoticeTold {
        seq: 11,
        ..NoticeTold::default()
    };
    assert_eq!(posted[2], bare);
    assert!(cx.host().requests::<NotifyChange>().is_empty());
}

#[test]
fn a_host_that_takes_read_and_raised_as_one_is_told_as_before() {
    let world = away_since_4();
    let cx = started_on(&world, &[NotifyChange::KIND]);
    assert!(cx.host().requests::<NotifyTold>().is_empty());
    let posted = cx.host().requests::<NotifyChange>();
    let fresh = |told: &NoticeOfChange| (told.seq, told.fresh);
    let fresh: Vec<(u64, bool)> = posted.iter().map(fresh).collect();
    assert_eq!(fresh, [(6, false), (9, true), (11, false)]);
}

#[test]
fn a_page_the_node_did_not_answer_keeps_its_place_and_the_next_answer_goes_on_from_there() {
    let world = World::default();
    world.live.borrow_mut().push(assigned(4));
    let mut cx = started(&world);
    world.down.set(true);
    world.makes(&mut cx, mention(5, Actor::Account(8), Kind::Added));
    assert_eq!(handed_seqs(&cx), [4]);
    assert_eq!(
        world.kept.borrow().get(&since_key(READER)),
        Some(&borsh::to_vec(&4u64).unwrap())
    );
    world.down.set(false);
    world.makes(&mut cx, mention(6, Actor::Account(8), Kind::Added));
    assert_eq!(handed_seqs(&cx), [4, 5, 6]);
}

#[test]
fn a_device_cut_off_while_it_ran_catches_up_as_one_that_starts() {
    let world = World::default();
    world.live.borrow_mut().push(assigned(4));
    let mut cx = started(&world);
    for seq in [6, 7, 9] {
        world.heard(mention(seq, Actor::Account(8), Kind::Added));
    }
    let called_here = Change {
        reason: Reason::Defined(conversations::attributed::HERE.into()),
        ..mention(10, Actor::Account(8), Kind::Added)
    };
    world.heard(called_here);
    world.strengths.borrow_mut().insert(10, Strength::Present);
    world.received.set(Some(6));
    world.taken_back.borrow_mut().insert(7);
    world.height.set(400);
    cx.host().stand::<Attribution>().moved();
    cx.run_until_parked();
    assert_eq!(
        raised(&cx),
        [(4, Past), (6, Received), (7, Past), (9, New)],
        "only what still stands and no device received is new, and nobody was here to be called"
    );
}

#[test]
fn a_change_its_program_will_not_word_for_the_reader_is_passed_and_the_next_raised() {
    let world = World::default();
    world.live.borrow_mut().push(assigned(4));
    let mut cx = started(&world);
    (world.refused.borrow_mut()).insert("m5".into(), ::error::code::UNAUTHORIZED);
    world.makes(&mut cx, mention(5, Actor::Account(8), Kind::Added));
    world.makes(&mut cx, mention(6, Actor::Account(8), Kind::Added));
    let posted = cx.host().requests::<NotifyFiled>();
    let seqs: Vec<u64> = posted.iter().map(|notice| notice.seq).collect();
    assert_eq!(seqs, [4, 6]);
    assert_eq!(
        world.kept.borrow().get(&since_key(READER)),
        Some(&borsh::to_vec(&6u64).unwrap())
    );
}

#[test]
fn a_change_the_node_did_not_answer_for_keeps_its_place_until_it_does() {
    let world = World::default();
    world.live.borrow_mut().push(assigned(4));
    let mut cx = started(&world);
    (world.refused.borrow_mut()).insert("m5".into(), refusal::NODE_FAILED);
    world.makes(&mut cx, mention(5, Actor::Account(8), Kind::Added));
    assert_eq!(handed_seqs(&cx), [4]);
    assert_eq!(
        world.kept.borrow().get(&since_key(READER)),
        Some(&borsh::to_vec(&4u64).unwrap())
    );
    world.refused.borrow_mut().clear();
    cx.host().stand::<Attribution>().moved();
    cx.run_until_parked();
    assert_eq!(handed_seqs(&cx), [4, 5], "with no notice made since");
    (world.refused.borrow_mut()).insert("m6".into(), refusal::NODE_FAILED);
    world.makes(&mut cx, mention(6, Actor::Account(8), Kind::Added));
    world.refused.borrow_mut().clear();
    world.makes(&mut cx, mention(7, Actor::Account(8), Kind::Added));
    assert_eq!(handed_seqs(&cx), [4, 5, 6, 7]);
}

#[test]
fn a_page_of_missed_notices_is_asked_for_at_once_and_handed_before_the_next_is_asked() {
    let world = World::default();
    world.live.borrow_mut().push(assigned(4));
    drop(started(&world));
    let page = PageRequest::default().limit() as usize;
    let missed: Vec<u64> = (5..).take(2 * page).collect();
    for seq in &missed {
        world.heard(mention(*seq, Actor::Account(8), Kind::Added));
    }
    world.words_held.set(true);
    let mut cx = started(&world);
    let asked = |cx: &TestNotifier<SidebarNotices>| {
        let asked = cx.host().requests::<Ask<Attribution>>().into_iter();
        let told = asked.filter_map(|query| match query {
            attribution::Query::Told { seq } => Some(seq),
            _ => None,
        });
        told.collect::<Vec<u64>>()
    };
    assert_eq!(asked(&cx), missed[..page]);
    assert!(handed_seqs(&cx).is_empty());
    world.words_held.set(false);
    cx.host().answer_held::<Ask<Attribution>>();
    world.words_held.set(true);
    cx.run_until_parked();
    assert_eq!(handed_seqs(&cx), missed[..page]);
    assert_eq!(asked(&cx), missed);
    world.words_held.set(false);
    cx.host().answer_held::<Ask<Attribution>>();
    cx.run_until_parked();
    assert_eq!(handed_seqs(&cx), missed);
}

#[test]
fn a_page_with_a_notice_the_node_did_not_answer_for_is_handed_whole_once_it_does() {
    let world = World::default();
    world.live.borrow_mut().push(assigned(4));
    drop(started(&world));
    for seq in [5, 6, 7] {
        world.heard(mention(seq, Actor::Account(8), Kind::Added));
    }
    (world.refused.borrow_mut()).insert("m5".into(), ::error::code::UNAUTHORIZED);
    (world.refused.borrow_mut()).insert("m6".into(), refusal::NODE_FAILED);
    let mut cx = started(&world);
    assert!(handed_seqs(&cx).is_empty());
    world.refused.borrow_mut().remove("m6");
    cx.host().stand::<Attribution>().moved();
    cx.run_until_parked();
    assert_eq!(handed_seqs(&cx), [6, 7]);
}

#[test]
fn a_second_run_posts_only_what_came_after_the_kept_change() {
    let world = World::default();
    world.live.borrow_mut().push(assigned(4));
    drop(started(&world));
    world.heard(mention(8, Actor::Account(8), Kind::Added));
    let cx = started(&world);
    let posted = cx.host().requests::<NotifyFiled>();
    let seqs: Vec<(u64, NoticeNews)> = posted
        .iter()
        .map(|notice| (notice.seq, notice.news))
        .collect();
    assert_eq!(seqs, [(8, New)]);
}
