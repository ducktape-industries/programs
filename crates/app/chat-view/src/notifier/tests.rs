//! Chat's notifier against a fake host and a fake device store: the lists and titles it answers
//! the sidebar, read from the names and rooms.
use super::*;
use crate::tests::{Answer, Asked, answer_both};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chat::{ChannelRow, PageResponse, PostPolicy, Principal, Query, Reply};
use conversations::{Block, Mark, MsgRow, Span};
use identity::Identity;
use view::methods::{
    self, Change, Changes, HostSession, Query as Ask, Session, StoreGet, StoreSet,
};
use view::testing::{FakeHost, TestNotifier};

fn page<T>(items: Vec<T>) -> PageResponse<T> {
    PageResponse {
        height: 1,
        items,
        next: None,
    }
}

fn room(id: &str, name: &str, head_seq: u64) -> ChannelInfo {
    ChannelInfo {
        channel: ChannelRow {
            id: id.into(),
            name: name.into(),
            created_at: 0,
            post_policy: PostPolicy::Open,
            owner: Principal::Account(9),
            archived: false,
        },
        head_seq: Some(head_seq),
        meta: Default::default(),
    }
}

fn mention(channel: &str, seq: u64) -> MsgRow {
    MsgRow {
        root_key: ::chat::room(channel).key(),
        seq,
        message_id: format!("m{seq}"),
        blocks: vec![Block::Paragraph(vec![Span {
            text: "@eddy".into(),
            marks: vec![Mark::Mention(Principal::Account(7))],
        }])],
        ..MsgRow::by(Principal::Account(8))
    }
}

fn session() -> Session {
    Session {
        signer: "0102".into(),
        account: Some(7),
        connected: true,
        chain_id: "testnet#0a1b2c3d".into(),
        ..Session::default()
    }
}

#[derive(Clone, Default)]
struct World {
    rooms: Rc<RefCell<Vec<ChannelInfo>>>,
    refuse_accounts: Rc<Cell<bool>>,
    kept: Rc<RefCell<BTreeMap<String, Vec<u8>>>>,
    seats: Rc<RefCell<Vec<String>>>,
}

impl World {
    fn notifier(&self) -> TestNotifier<ChatNotices> {
        let notifier = TestNotifier::new();
        let host = notifier.host();
        self.answer(&host);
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
        notifier
    }

    fn answer(&self, host: &FakeHost) {
        let world = self.clone();
        host.handle::<Ask<Identity>>(move |query| match query {
            identity::Query::List { .. } if world.refuse_accounts.get() => {
                Err(view::host::Error::new("refused", "the node is busy"))
            }
            identity::Query::List { .. } => {
                let profile = |number, name: &str| chat::Profile {
                    number,
                    name: name.into(),
                    kind: chat::Kind::User,
                };
                let roster = [profile(7, "eddy"), profile(8, "reviewer")];
                Ok(identity::Reply::Accounts(page(
                    roster.map(crate::tests::account).to_vec(),
                )))
            }
            query => panic!("unexpected identity query: {query:?}"),
        });
        let world = self.clone();
        answer_both(host, move |query| {
            Ok(match query {
                Asked::Chat(Query::Channels { .. }) => {
                    Answer::Rooms(page(world.rooms.borrow().clone()))
                }
                Asked::Chat(Query::Channel { channel_id }) => {
                    let rooms = world.rooms.borrow();
                    let room = rooms.iter().find(|room| room.channel.id == channel_id);
                    Answer::Room(room.cloned())
                }
                Asked::Chat(Query::Seated { channel_ids, .. }) => Answer::Chat(Reply::Seated(
                    (channel_ids.into_iter())
                        .filter(|room| world.seats.borrow().contains(room))
                        .collect(),
                )),
                Asked::Chat(Query::Peer { .. }) => Answer::Chat(Reply::Peer(None)),
                query => panic!("unexpected query: {query:?}"),
            })
        });
    }

    fn start(&self, notifier: &mut TestNotifier<ChatNotices>) {
        notifier.start();
        notifier.host().stream::<HostSession>().send(session());
        notifier.run_until_parked();
    }

    fn seat(&self, notifier: &mut TestNotifier<ChatNotices>, room: &str) {
        self.seats.borrow_mut().push(room.to_owned());
        let seat = chat::tables::MEMBERS.key(&(room.to_owned(), Principal::Account(7)));
        (notifier.host().stream::<Changes<chat::Chat>>()).send(Some(Change {
            height: 2,
            keys: vec![seat],
        }));
        notifier.run_until_parked();
    }

    fn post(&self, notifier: &mut TestNotifier<ChatNotices>, rows: Vec<MsgRow>) {
        for row in rows {
            for info in self.rooms.borrow_mut().iter_mut() {
                if info.channel.id == crate::place::of(&row) {
                    info.head_seq = info.head_seq.max(Some(row.seq));
                }
            }
            let key = conversations::tables::HEADS.key(&row.root_key);
            notifier
                .host()
                .stream::<Changes<::conversations::Conversations>>()
                .send(Some(Change {
                    height: 2,
                    keys: vec![key],
                }));
        }
        notifier.run_until_parked();
    }
}

fn answered(notifier: &TestNotifier<ChatNotices>) -> Vec<(u64, methods::Listing)> {
    (notifier
        .host()
        .requests::<methods::AnswerList>()
        .into_iter())
    .map(|answer| (answer.ask, answer.listing))
    .collect()
}

fn listed(listing: &methods::Listing) -> Vec<String> {
    let methods::Listing::Page(page) = listing else {
        panic!("not a page: {listing:?}");
    };
    let mut items: Vec<String> = page.rows.iter().map(|row| row.item.clone()).collect();
    items.sort();
    items
}

#[test]
fn an_open_list_ask_is_answered_again_as_its_seats_move_until_it_closes() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("general", "General", 1), room("random", "Random", 0)];
    *world.seats.borrow_mut() = vec!["general".into()];
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    let asks = notifier.host().stream::<methods::WatchListAsks>();
    asks.send(methods::ListAsked::Open { ask: 1, limit: 10 });
    notifier.run_until_parked();
    let told = answered(&notifier);
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(
        (told[0].0, listed(&told[0].1)),
        (1, vec!["general".to_owned()])
    );

    world.seat(&mut notifier, "random");
    let told = answered(&notifier);
    assert_eq!(told.len(), 2, "{told:?}");
    assert_eq!(
        listed(&told[1].1),
        vec!["general".to_owned(), "random".to_owned()]
    );

    asks.send(methods::ListAsked::Closed { ask: 1 });
    notifier.run_until_parked();
    world.post(&mut notifier, vec![mention("general", 2)]);
    assert_eq!(answered(&notifier).len(), 2);
}

#[test]
fn a_seat_a_block_writes_alone_is_listed_without_a_post() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("general", "General", 1), room("random", "Random", 0)];
    *world.seats.borrow_mut() = vec!["general".into()];
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    let asks = notifier.host().stream::<methods::WatchListAsks>();
    asks.send(methods::ListAsked::Open { ask: 1, limit: 10 });
    notifier.run_until_parked();
    world.seat(&mut notifier, "random");
    let told = answered(&notifier);
    let last = told.last().expect("answered");
    assert_eq!(
        listed(&last.1),
        vec!["general".to_owned(), "random".to_owned()],
        "{told:?}"
    );
}

#[test]
fn a_message_in_a_room_asks_for_no_seat_and_answers_no_list_again() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("general", "General", 1), room("random", "Random", 0)];
    *world.seats.borrow_mut() = vec!["general".into()];
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    let asks = notifier.host().stream::<methods::WatchListAsks>();
    asks.send(methods::ListAsked::Open { ask: 1, limit: 10 });
    notifier.run_until_parked();
    let asked = |notifier: &TestNotifier<ChatNotices>| {
        let chat = notifier.host().requests::<Ask<chat::Chat>>();
        let seats = (chat.iter()).filter(|query| matches!(query, Query::Seated { .. }));
        (seats.count(), answered(notifier).len())
    };
    let before = asked(&notifier);
    assert_eq!(before, (1, 1));
    for seq in 2..5 {
        world.post(&mut notifier, vec![mention("general", seq)]);
        assert_eq!(asked(&notifier), before, "message {seq}");
    }
}

#[test]
fn a_list_ask_whose_names_will_not_read_is_answered_failed() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("general", "General", 1)];
    world.refuse_accounts.set(true);
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    let asks = notifier.host().stream::<methods::WatchListAsks>();
    asks.send(methods::ListAsked::Open { ask: 1, limit: 10 });
    notifier.run_until_parked();
    let told = answered(&notifier);
    assert!(
        matches!(told.last(), Some((1, methods::Listing::Failed(_)))),
        "{told:?}"
    );
}

fn folder_answered(notifier: &TestNotifier<ChatNotices>) -> Vec<(u64, methods::FolderListing)> {
    (notifier
        .host()
        .requests::<methods::AnswerFolderList>()
        .into_iter())
    .map(|answer| (answer.ask, answer.listing))
    .collect()
}

#[test]
fn a_level_ask_is_answered_flat_as_the_list_holds_no_folders() {
    use methods::{FolderAsked, FolderListing, FolderPage, FolderRow, ListRow};
    let world = World::default();
    *world.rooms.borrow_mut() = vec![
        room("general", "General", 0),
        room("jobs", "jobs", 0),
        room("jobs-1", "jobs/j-1", 0),
        room("jobs-2", "jobs / j-2", 0),
    ];
    *world.seats.borrow_mut() = vec![
        "general".into(),
        "jobs".into(),
        "jobs-1".into(),
        "jobs-2".into(),
    ];
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    let flat_asks = notifier.host().stream::<methods::WatchListAsks>();
    let level_asks = notifier.host().stream::<methods::WatchFolderAsks>();
    flat_asks.send(methods::ListAsked::Open { ask: 1, limit: 10 });
    level_asks.send(FolderAsked::Open {
        ask: 2,
        folder: None,
        limit: 10,
    });
    level_asks.send(FolderAsked::Open {
        ask: 3,
        folder: Some("jobs".into()),
        limit: 1,
    });
    notifier.run_until_parked();
    let item = |item: &str, title: &str| ListRow {
        item: item.into(),
        title: title.into(),
    };
    let flat = answered(&notifier);
    let Some((1, methods::Listing::Page(page))) = flat.last() else {
        panic!("{flat:?}");
    };
    assert_eq!(
        page.rows,
        vec![
            item("general", "#General"),
            item("jobs", "#jobs"),
            item("jobs-1", "#jobs/j-1"),
            item("jobs-2", "#jobs / j-2"),
        ],
        "the flat list is the rooms in chat's order, each by its whole name"
    );
    let levels = folder_answered(&notifier);
    let last = |ask: u64| {
        (levels.iter().rev())
            .find(|(asked, _)| *asked == ask)
            .map(|(_, listing)| listing.clone())
    };
    assert_eq!(
        last(2),
        Some(FolderListing::Page(FolderPage {
            rows: vec![
                FolderRow::Item(item("general", "#General")),
                FolderRow::Item(item("jobs", "#jobs")),
                FolderRow::Item(item("jobs-1", "#jobs/j-1")),
                FolderRow::Item(item("jobs-2", "#jobs / j-2")),
            ],
            more: false,
        })),
        "the top holds every room: where a room sits is the workspace's, not a name's"
    );
    assert_eq!(
        last(3),
        Some(FolderListing::Page(FolderPage {
            rows: Vec::new(),
            more: false,
        })),
        "a name's folder holds nothing"
    );
    level_asks.send(FolderAsked::Closed { ask: 2 });
    level_asks.send(FolderAsked::Closed { ask: 3 });
    notifier.run_until_parked();
    let told = folder_answered(&notifier).len();
    world.post(&mut notifier, vec![mention("general", 2)]);
    assert_eq!(
        folder_answered(&notifier).len(),
        told,
        "a closed ask hears nothing"
    );
}

fn titles_told(notifier: &TestNotifier<ChatNotices>) -> Vec<methods::TitleAnswer> {
    notifier.host().requests::<methods::AnswerTitles>()
}

#[test]
fn a_title_ask_is_told_each_room_as_its_window_titles_it_and_again_once_it_is_renamed() {
    use methods::{ListRow, TitleAnswer, TitleAsked};
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("general", "General", 0), room("random", "Random", 0)];
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    let asks = notifier.host().stream::<methods::WatchTitleAsks>();
    asks.send(TitleAsked::Open {
        ask: 1,
        items: vec!["general".into(), "general/5".into(), "gone".into()],
    });
    notifier.run_until_parked();
    let row = |item: &str, title: &str| ListRow {
        item: item.into(),
        title: title.into(),
    };
    assert_eq!(
        titles_told(&notifier),
        [TitleAnswer {
            ask: 1,
            rows: vec![row("general", "#General"), row("general/5", "#General")],
        }],
        "a thread is titled as its room, and a room chat does not hold is not told"
    );
    for info in world.rooms.borrow_mut().iter_mut() {
        if info.channel.id == "general" {
            info.channel.name = "Lobby".into();
        }
    }
    notifier
        .host()
        .stream::<Changes<chat::Chat>>()
        .send(Some(Change {
            height: 4,
            keys: vec![chat::tables::CHANNELS.key(&"general".to_owned())],
        }));
    notifier.run_until_parked();
    assert_eq!(
        titles_told(&notifier).last(),
        Some(&TitleAnswer {
            ask: 1,
            rows: vec![row("general", "#Lobby"), row("general/5", "#Lobby")],
        })
    );
}

fn endings_told(notifier: &TestNotifier<ChatNotices>) -> Vec<methods::EndedAnswer> {
    notifier.host().requests::<methods::AnswerEnded>()
}

#[test]
fn an_ending_ask_is_told_a_room_and_its_threads_once_the_room_is_archived() {
    use methods::{EndedAnswer, TitleAsked};
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("jobs", "jobs/j-1", 0), room("random", "Random", 0)];
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    let asks = notifier.host().stream::<methods::WatchEndingAsks>();
    asks.send(TitleAsked::Open {
        ask: 1,
        items: vec!["jobs".into(), "jobs/5".into(), "random".into()],
    });
    notifier.run_until_parked();
    assert!(
        endings_told(&notifier).is_empty(),
        "no room asked is archived yet"
    );
    for info in world.rooms.borrow_mut().iter_mut() {
        if info.channel.id == "jobs" {
            info.channel.archived = true;
        }
    }
    notifier
        .host()
        .stream::<Changes<chat::Chat>>()
        .send(Some(Change {
            height: 4,
            keys: vec![chat::tables::CHANNELS.key(&"jobs".to_owned())],
        }));
    notifier.run_until_parked();
    assert_eq!(
        endings_told(&notifier),
        [EndedAnswer {
            ask: 1,
            items: vec!["jobs".into(), "jobs/5".into()],
        }],
        "the room and its thread end together, and the room still standing is not told"
    );
}
