//! Sidebar's notifier against a fake host: attribution's changes and conversations' labels as
//! scripted answers, and a device store that outlives its runs.
use super::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use attribution::{Actor, Cause, Object, PageResponse, Source, Strength};
use view::methods::{HostSession, Query as Ask, Session, StoreGet, StoreSet};
use view::testing::TestNotifier;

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
            program: <Conversations as Program>::NAME.into(),
            object: Object {
                kind: conversations::attributed::MESSAGE.into(),
                id: format!("m{seq}"),
            },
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
            object: Object {
                kind: "block".into(),
                id: "31.5".into(),
            },
        },
        ..mention(seq, Actor::Account(8), Kind::Added)
    }
}

const PAGES: &str = "ducktape-industries/pages";

fn place(object: &Resource) -> Option<conversations::Address> {
    let (page, block) = object.id.split_once('.')?;
    let paged = object.program == PAGES && object.kind == "block";
    paged.then(|| conversations::Address {
        resource: Resource {
            program: PAGES.into(),
            kind: "page".into(),
            id: page.into(),
        },
        anchor: vec![conversations::Part {
            kind: "block".into(),
            id: block.into(),
        }],
    })
}

fn assigned(seq: u64) -> Change {
    Change {
        source: Source {
            program: "ducktape-industries/task".into(),
            object: Object {
                kind: "task".into(),
                id: "1169".into(),
            },
        },
        reason: Reason::Assignment,
        ..mention(seq, Actor::Account(17), Kind::Added)
    }
}

fn review_asked(seq: u64) -> Change {
    Change {
        source: Source {
            program: forge::PROGRAM.into(),
            object: Object {
                kind: "change".into(),
                id: "programs:1971".into(),
            },
        },
        reason: Reason::Defined(forge::REVIEW.into()),
        ..mention(seq, Actor::Account(8), Kind::Added)
    }
}

#[derive(Clone, Default)]
struct World {
    live: Rc<RefCell<Vec<Change>>>,
    changes: Rc<RefCell<BTreeMap<u64, Change>>>,
    strengths: Rc<RefCell<BTreeMap<u64, Strength>>>,
    kept: Rc<RefCell<BTreeMap<String, Vec<u8>>>>,
    messages: Rc<RefCell<BTreeMap<String, conversations::MsgRow>>>,
    down: Rc<Cell<bool>>,
    live_down: Rc<Cell<bool>>,
    refused: Rc<RefCell<BTreeMap<String, &'static str>>>,
    fanned: bool,
    paged: bool,
    received: Rc<Cell<Option<u64>>>,
    taken_back: Rc<RefCell<BTreeSet<u64>>>,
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
        if !self.fanned {
            host.refuse::<RecipientList>(refusal::UNKNOWN_REQUEST, "no recipients here");
        }
        let world = self.clone();
        host.handle::<Ask<Attribution>>(move |query| match query {
            attribution::Query::LiveNotices { page, .. } => {
                if world.live_down.get() {
                    return Err(away());
                }
                let mut newest_first = world.live.borrow().clone();
                newest_first.sort_by_key(|change| std::cmp::Reverse(change.seq));
                let (items, next) = match world.paged {
                    false => (newest_first, None),
                    true => {
                        let at = page.after.map_or(0, |after| after[0] as usize);
                        let next = (at + 1 < newest_first.len()).then(|| vec![(at + 1) as u8]);
                        (newest_first.into_iter().skip(at).take(1).collect(), next)
                    }
                };
                let items = items.into_iter().map(|change| world.told(change));
                Ok(attribution::Reply::Notices(PageResponse {
                    height: 1,
                    items: items.collect(),
                    next,
                }))
            }
            attribution::Query::Notices { after, .. } => {
                let changes = world.changes.borrow();
                let newer = changes.range(after + 1..);
                let newer = newer.map(|(_, change)| world.told(change.clone()));
                Ok(attribution::Reply::Notices(PageResponse {
                    height: 1,
                    items: newer.collect(),
                    next: None,
                }))
            }
            attribution::Query::Notice { .. } if world.down.get() => Err(view::host::Error::new(
                refusal::UNKNOWN_REQUEST,
                "attribution is down",
            )),
            attribution::Query::Notice { seq } => Ok(attribution::Reply::Notice(
                world
                    .changes
                    .borrow()
                    .get(&seq)
                    .cloned()
                    .map(|change| world.told(change)),
            )),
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
            other => panic!("the notifier asked attribution {other:?}"),
        });
        let world = self.clone();
        host.handle::<Ask<Conversations>>(move |query| match query {
            conversations::Query::Label { resource } => {
                match world.refused.borrow().get(&resource.id) {
                    Some(code) => Err(view::host::Error::new(*code, "kept to its readers")),
                    None => Ok(conversations::Reply::Label(label(&resource))),
                }
            }
            conversations::Query::MessageById { message_id } => Ok(conversations::Reply::Message(
                world.messages.borrow().get(&message_id).cloned(),
            )),
            conversations::Query::PlaceOf { object } => {
                Ok(conversations::Reply::Place(place(&object)))
            }
            other => panic!("the notifier asked conversations {other:?}"),
        });
        host.handle::<Ask<identity::Identity>>(move |query| match query {
            identity::Query::Profile { number } => {
                let known = match number {
                    8 => Some(("ada", identity::Kind::User)),
                    165 => Some((
                        "ducktape-industries/task",
                        identity::Kind::System("ducktape-industries/task".into()),
                    )),
                    _ => None,
                };
                Ok(identity::Reply::Profile(known.map(|(name, kind)| {
                    identity::Profile {
                        number,
                        name: name.into(),
                        kind,
                    }
                })))
            }
            other => panic!("the notifier asked identity {other:?}"),
        });
        notifier
    }

    fn heard(&self, change: Change) {
        self.changes.borrow_mut().insert(change.seq, change);
    }

    fn told(&self, change: Change) -> Notice {
        let strength = self.strengths.borrow().get(&change.seq).copied();
        let strength = strength.unwrap_or(Strength::Alert);
        Notice { change, strength }
    }
}

fn label(resource: &Resource) -> Option<conversations::Label> {
    let message = resource.kind == conversations::attributed::MESSAGE;
    let label = match (message, resource.program.as_str()) {
        (true, _) => conversations::Label {
            title: "engineering".into(),
            path: vec![
                "chat".into(),
                "room".into(),
                "engineering".into(),
                resource.id[1..].into(),
            ],
        },
        (false, "chat") => conversations::Label {
            title: "engineering".into(),
            path: vec![resource.id.clone()],
        },
        (false, _) => conversations::Label {
            title: "Notifications".into(),
            path: vec![resource.id.clone()],
        },
    };
    Some(label)
}

fn heads_to(seqs: &[u64]) -> Option<Heads> {
    let keys = seqs
        .iter()
        .map(|seq| attribution::tables::NOTICES.key(&(READER, *seq)));
    Some(Heads {
        height: 9,
        keys: keys.collect(),
    })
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
fn a_reader_for_a_recipient_keeps_and_reads_its_place_in_that_accounts_own_store() {
    let world = World {
        fanned: true,
        ..World::default()
    };
    world.live.borrow_mut().push(assigned(4));
    let mut cx = world.notifier();
    let recipients = cx.host().stream::<RecipientList>();
    cx.start();
    recipients.send(vec![session()]);
    cx.run_until_parked();
    let read = cx.host().addressed::<StoreGet>();
    assert_eq!(read, [(READER, since_key(READER))]);
    let kept = cx.host().addressed::<StoreSet>();
    let keys: Vec<(u64, String)> = kept.into_iter().map(|(to, (key, _))| (to, key)).collect();
    assert_eq!(keys, [(READER, since_key(READER))]);
    assert_eq!(
        cx.host().requests::<StoreSet>().len(),
        1,
        "the place is kept in the recipient's store alone"
    );
}

#[test]
fn a_first_run_logs_what_is_live_without_a_banner_and_keeps_where_it_read_to() {
    let world = World::default();
    world
        .live
        .borrow_mut()
        .extend([assigned(4), mention(6, Actor::Account(8), Kind::Added)]);
    let cx = started(&world);
    let posted = cx.host().requests::<NotifyChange>();
    let seqs: Vec<u64> = posted.iter().map(|notice| notice.seq).collect();
    assert_eq!(seqs, [4, 6]);
    assert!(posted.iter().all(|notice| !notice.fresh));
    assert_eq!(
        world.kept.borrow().get(&since_key(READER)),
        Some(&borsh::to_vec(&6u64).unwrap())
    );
}

#[test]
fn a_reply_in_a_thread_the_reader_took_part_in_is_no_notice() {
    let world = World::default();
    world.live.borrow_mut().push(assigned(4));
    let mut cx = started(&world);
    world.heard(in_thread(5));
    world.heard(mention(6, Actor::Account(8), Kind::Added));
    cx.host()
        .stream::<Changes<Attribution>>()
        .send(heads_to(&[5, 6]));
    cx.run_until_parked();
    let posted = cx.host().requests::<NotifyChange>();
    let seqs: Vec<u64> = posted.iter().map(|notice| notice.seq).collect();
    assert_eq!(seqs, [4, 6]);
}

#[test]
fn a_device_that_read_before_reads_its_standing_unaddressed_replies_once() {
    let world = World::default();
    let kept = borsh::to_vec(&3u64).unwrap();
    world.kept.borrow_mut().insert(since_key(READER), kept);
    world
        .live
        .borrow_mut()
        .extend([in_thread(2), mention(3, Actor::Account(8), Kind::Added)]);
    let cx = started(&world);
    let posted = cx.host().requests::<NotifyChange>();
    let handed: Vec<(u64, bool)> = posted
        .iter()
        .map(|notice| (notice.seq, notice.fresh))
        .collect();
    assert_eq!(
        handed,
        [(2, false)],
        "the reply is handed read, the mention left as it was"
    );
    assert!(world.kept.borrow().contains_key(&swept_key(READER)));
    let again = started(&world);
    assert!(again.host().requests::<NotifyChange>().is_empty());
}

fn away() -> view::host::Error {
    view::host::Error::new(refusal::NOT_CONNECTED, "the node is away")
}

fn handed_seqs(cx: &TestNotifier<SidebarNotices>) -> Vec<u64> {
    let posted = cx.host().requests::<NotifyChange>();
    posted.iter().map(|notice| notice.seq).collect()
}

#[test]
fn the_sweep_goes_a_page_a_read_after_the_new_changes() {
    let world = World {
        paged: true,
        ..World::default()
    };
    let kept = borsh::to_vec(&3u64).unwrap();
    world.kept.borrow_mut().insert(since_key(READER), kept);
    let standing = [
        in_thread(1),
        in_thread(2),
        mention(3, Actor::Account(8), Kind::Added),
    ];
    world.live.borrow_mut().extend(standing);
    world.heard(mention(6, Actor::Account(8), Kind::Added));
    let cx = started(&world);
    let posted = cx.host().requests::<NotifyChange>();
    let handed: Vec<(u64, bool)> = posted
        .iter()
        .map(|notice| (notice.seq, notice.fresh))
        .collect();
    assert_eq!(
        handed,
        [(6, true), (2, false), (1, false)],
        "the new mention is not held behind the standing replies"
    );
    assert!(world.kept.borrow().contains_key(&swept_key(READER)));
    assert!(!world.kept.borrow().contains_key(&sweep_at_key(READER)));
}

#[test]
fn a_sweep_page_the_node_did_not_answer_keeps_its_place_and_the_new_changes_go() {
    let world = World {
        paged: true,
        ..World::default()
    };
    let kept = borsh::to_vec(&3u64).unwrap();
    world.kept.borrow_mut().insert(since_key(READER), kept);
    world
        .live
        .borrow_mut()
        .extend([in_thread(2), mention(3, Actor::Account(8), Kind::Added)]);
    world.heard(mention(6, Actor::Account(8), Kind::Added));
    world.live_down.set(true);
    let mut cx = started(&world);
    assert_eq!(handed_seqs(&cx), [6]);
    assert!(!world.kept.borrow().contains_key(&swept_key(READER)));
    world.live_down.set(false);
    world.heard(mention(7, Actor::Account(8), Kind::Added));
    cx.host()
        .stream::<Changes<Attribution>>()
        .send(heads_to(&[7]));
    cx.run_until_parked();
    assert_eq!(handed_seqs(&cx), [6, 7, 2]);
    assert!(world.kept.borrow().contains_key(&swept_key(READER)));
}

#[test]
fn a_mention_is_worded_with_its_conversation_and_left_for_the_host_to_name() {
    let world = World::default();
    world.live.borrow_mut().push(assigned(4));
    let mut cx = started(&world);
    world.heard(mention(5, Actor::Account(8), Kind::Added));
    cx.host()
        .stream::<Changes<Attribution>>()
        .send(heads_to(&[5]));
    cx.run_until_parked();
    let posted = cx.host().requests::<NotifyChange>();
    let mention = posted.last().expect("the mention is posted");
    assert_eq!(mention.seq, 5);
    assert!(mention.fresh);
    assert_eq!(mention.item, "engineering");
    assert_eq!(mention.notice.body, "Mentioned you");
    let named = (mention.notice.tag.as_str(), mention.notice.link.as_str());
    assert_eq!(named, ("", ""));
}

#[test]
fn what_a_programs_own_notifier_still_raises_is_not_raised_here_too() {
    let world = World::default();
    world.live.borrow_mut().push(assigned(4));
    let mut cx = started(&world);
    world.heard(review_asked(5));
    cx.host()
        .stream::<Changes<Attribution>>()
        .send(heads_to(&[5]));
    cx.run_until_parked();
    let posted = cx.host().requests::<NotifyChange>();
    let seqs: Vec<u64> = posted.iter().map(|notice| notice.seq).collect();
    assert_eq!(seqs, [4]);
}

#[test]
fn a_change_to_a_part_of_an_item_is_filed_under_its_place() {
    let world = World::default();
    world.live.borrow_mut().push(assigned(4));
    let mut cx = started(&world);
    world.heard(block_mention(5));
    cx.host()
        .stream::<Changes<Attribution>>()
        .send(heads_to(&[5]));
    cx.run_until_parked();
    let posted = cx.host().requests::<NotifyChange>();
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
    world.heard(requested);
    world.heard(mention(6, Actor::Account(8), Kind::Added));
    world.heard(called_here);
    let mut strengths = world.strengths.borrow_mut();
    strengths.insert(5, Strength::Quiet);
    strengths.insert(7, Strength::Present);
    drop(strengths);
    cx.host()
        .stream::<Changes<Attribution>>()
        .send(heads_to(&[5, 6, 7]));
    cx.run_until_parked();
    let posted = cx.host().requests::<NotifyChange>();
    let seqs: Vec<(u64, bool)> = posted
        .iter()
        .map(|notice| (notice.seq, notice.fresh))
        .collect();
    assert_eq!(
        seqs,
        [(4, false), (6, true), (7, true)],
        "quiet is filed nowhere; alert, and present while followed, are new"
    );
}

#[test]
fn a_withdrawal_goes_to_the_host_by_its_seq_whoever_made_it() {
    let world = World::default();
    world
        .live
        .borrow_mut()
        .push(mention(5, Actor::Account(8), Kind::Added));
    let mut cx = started(&world);
    world.heard(mention(9, Actor::Account(8), Kind::Withdrawn));
    world.heard(mention(10, Actor::Account(READER), Kind::Withdrawn));
    cx.host()
        .stream::<Changes<Attribution>>()
        .send(heads_to(&[9, 10]));
    cx.run_until_parked();
    let posted = cx.host().requests::<NotifyChange>();
    let bare = |seq| NoticeOfChange {
        seq,
        ..NoticeOfChange::default()
    };
    assert_eq!(posted[1..], [bare(9), bare(10)]);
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
    let posted = cx.host().requests::<NotifyChange>();
    let seqs: Vec<u64> = posted.iter().map(|notice| notice.seq).collect();
    assert_eq!(seqs, [9]);
}

fn raised(cx: &TestNotifier<SidebarNotices>) -> Vec<(u64, bool)> {
    let posted = cx.host().requests::<NotifyChange>();
    posted
        .iter()
        .map(|notice| (notice.seq, notice.fresh))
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
        [(6, false), (7, true), (8, false)],
        "a notice taken back while the device was away is filed read, then comes down"
    );
}

#[test]
fn a_catch_up_raises_none_another_device_received() {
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
        [(6, false), (9, true)],
        "what a device of the account received through 7 is filed read here"
    );
}

#[test]
fn a_failed_read_keeps_its_place_and_the_next_move_reads_from_there() {
    let world = World::default();
    world.live.borrow_mut().push(assigned(4));
    let mut cx = started(&world);
    world.down.set(true);
    world.heard(mention(5, Actor::Account(8), Kind::Added));
    let heads = cx.host().stream::<Changes<Attribution>>();
    heads.send(heads_to(&[5]));
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<NotifyChange>().len(), 1);
    assert_eq!(
        world.kept.borrow().get(&since_key(READER)),
        Some(&borsh::to_vec(&4u64).unwrap())
    );
    world.down.set(false);
    world.heard(mention(6, Actor::Account(8), Kind::Added));
    heads.send(heads_to(&[6]));
    cx.run_until_parked();
    let posted = cx.host().requests::<NotifyChange>();
    let seqs: Vec<u64> = posted.iter().map(|notice| notice.seq).collect();
    assert_eq!(seqs, [4, 5, 6]);
}

#[test]
fn a_change_its_program_will_not_word_for_the_reader_is_passed_and_the_next_raised() {
    let world = World::default();
    world.live.borrow_mut().push(assigned(4));
    let mut cx = started(&world);
    (world.refused.borrow_mut()).insert("m5".into(), ::error::code::UNAUTHORIZED);
    world.heard(mention(5, Actor::Account(8), Kind::Added));
    world.heard(mention(6, Actor::Account(8), Kind::Added));
    cx.host()
        .stream::<Changes<Attribution>>()
        .send(heads_to(&[5, 6]));
    cx.run_until_parked();
    let posted = cx.host().requests::<NotifyChange>();
    let seqs: Vec<u64> = posted.iter().map(|notice| notice.seq).collect();
    assert_eq!(seqs, [4, 6]);
    assert_eq!(
        world.kept.borrow().get(&since_key(READER)),
        Some(&borsh::to_vec(&6u64).unwrap())
    );
}

#[test]
fn a_change_the_node_did_not_answer_for_keeps_its_place() {
    let world = World::default();
    world.live.borrow_mut().push(assigned(4));
    let mut cx = started(&world);
    (world.refused.borrow_mut()).insert("m5".into(), refusal::NODE_FAILED);
    world.heard(mention(5, Actor::Account(8), Kind::Added));
    let heads = cx.host().stream::<Changes<Attribution>>();
    heads.send(heads_to(&[5]));
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<NotifyChange>().len(), 1);
    assert_eq!(
        world.kept.borrow().get(&since_key(READER)),
        Some(&borsh::to_vec(&4u64).unwrap())
    );
    world.refused.borrow_mut().clear();
    world.heard(mention(6, Actor::Account(8), Kind::Added));
    heads.send(heads_to(&[6]));
    cx.run_until_parked();
    let posted = cx.host().requests::<NotifyChange>();
    let seqs: Vec<u64> = posted.iter().map(|notice| notice.seq).collect();
    assert_eq!(seqs, [4, 5, 6]);
}

#[test]
fn a_second_run_posts_only_what_came_after_the_kept_change() {
    let world = World::default();
    world.live.borrow_mut().push(assigned(4));
    drop(started(&world));
    world.heard(mention(8, Actor::Account(8), Kind::Added));
    let cx = started(&world);
    let posted = cx.host().requests::<NotifyChange>();
    let seqs: Vec<(u64, bool)> = posted
        .iter()
        .map(|notice| (notice.seq, notice.fresh))
        .collect();
    assert_eq!(seqs, [(8, true)]);
}

#[test]
fn a_message_says_who_sent_it_and_its_first_line_and_one_with_no_text_what_it_is() {
    let world = World::default();
    world.live.borrow_mut().push(assigned(4));
    let mut cx = started(&world);
    let said = |seq: u64, text: &str| conversations::MsgRow {
        message_id: format!("m{seq}"),
        text: text.into(),
        ..conversations::MsgRow::by(conversations::Principal::Account(8))
    };
    world
        .messages
        .borrow_mut()
        .insert("m5".into(), said(5, "the build is green\nmore below"));
    world.messages.borrow_mut().insert("m6".into(), said(6, ""));
    world.heard(mention(5, Actor::Account(8), Kind::Added));
    world.heard(mention(6, Actor::Account(8), Kind::Added));
    cx.host()
        .stream::<Changes<Attribution>>()
        .send(heads_to(&[5, 6]));
    cx.run_until_parked();
    let posted = cx.host().requests::<NotifyChange>();
    let bodies: Vec<(u64, &str)> = posted
        .iter()
        .map(|notice| (notice.seq, notice.notice.body.as_str()))
        .collect();
    assert_eq!(
        bodies,
        [
            (4, "Assigned to you"),
            (5, "ada: the build is green"),
            (6, "ada: Mentioned you")
        ]
    );
}

#[test]
fn a_programs_notice_says_its_update_and_a_persons_notice_says_who_sent_it() {
    let world = World::default();
    world.live.borrow_mut().push(assigned(4));
    let mut cx = started(&world);
    let notice = |detail: &str| conversations::message::Notice {
        kind: "task".into(),
        group: "task-1300".into(),
        subject: "views read only what changed".into(),
        link: None,
        status: conversations::message::Status::Note,
        detail: detail.into(),
        concerns: vec![READER],
    };
    let posted_by = |seq: u64, author: u64, detail: &str| conversations::MsgRow {
        message_id: format!("m{seq}"),
        blocks: vec![conversations::message::Block::Notice(notice(detail))],
        text: format!("views read only what changed note — {detail}"),
        ..conversations::MsgRow::by(conversations::Principal::Account(author))
    };
    let mut messages = world.messages.borrow_mut();
    messages.insert("m5".into(), posted_by(5, 165, "status: Active\nmore below"));
    messages.insert("m6".into(), posted_by(6, 8, "status: Done"));
    drop(messages);
    world.heard(mention(5, Actor::Account(8), Kind::Added));
    world.heard(mention(6, Actor::Account(8), Kind::Added));
    cx.host()
        .stream::<Changes<Attribution>>()
        .send(heads_to(&[5, 6]));
    cx.run_until_parked();
    let posted = cx.host().requests::<NotifyChange>();
    let bodies: Vec<(u64, &str)> = posted
        .iter()
        .map(|notice| (notice.seq, notice.notice.body.as_str()))
        .collect();
    assert_eq!(
        bodies,
        [
            (4, "Assigned to you"),
            (5, "status: Active"),
            (6, "ada: status: Done")
        ]
    );
}
