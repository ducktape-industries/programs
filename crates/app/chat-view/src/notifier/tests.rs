//! Chat's notifier against a fake host and a fake device store that outlives
//! its runs, as the app keeps it between launches.
use super::*;
use crate::tests::{Answer, Asked, answer_both};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chat::{ChannelRow, PageResponse, PostPolicy, Query, Reply};
use conversations::{Block, Mark, Span};
use identity::Identity;
use view::methods::{
    self, Change, Changes, HostScreen, HostSession, NotifyPostAbout, NotifySeen, Query as Ask,
    Session, StoreChanges, StoreGet, StoreSet,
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
        head_seq,
        meta: Default::default(),
    }
}

fn row(channel: &str, seq: u64, author: u64, blocks: Vec<Block>) -> MsgRow {
    MsgRow {
        root_key: ::chat::room(channel).key(),
        seq,
        message_id: format!("m{seq}"),
        blocks,
        ..MsgRow::by(Principal::Account(author))
    }
}

fn reply(channel: &str, seq: u64, author: u64, root: u64, blocks: Vec<Block>) -> MsgRow {
    MsgRow {
        thread: Some(root),
        ..row(channel, seq, author, blocks)
    }
}

fn said(text: &str, marks: Vec<Mark>) -> Vec<Block> {
    vec![Block::Paragraph(vec![Span {
        text: text.into(),
        marks,
    }])]
}

fn mention(channel: &str, seq: u64) -> MsgRow {
    row(
        channel,
        seq,
        8,
        said("@eddy", vec![Mark::Mention(Principal::Account(7))]),
    )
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
    rows: Rc<RefCell<Vec<MsgRow>>>,
    followed: Rc<RefCell<BTreeMap<String, Followed>>>,
    asked_roots: Rc<RefCell<Vec<Vec<u64>>>>,
    refuse_followed: Rc<Cell<bool>>,
    refuse_accounts: Rc<Cell<bool>>,
    refuse_unread: Rc<Cell<bool>>,
    refuse_messages: Rc<Cell<bool>>,
    unreadable: Rc<RefCell<Vec<String>>>,
    choices: Rc<RefCell<BTreeMap<String, Choice>>>,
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
                let profile = |number, name: &str, kind| chat::Profile {
                    number,
                    name: name.into(),
                    kind,
                };
                let idle = chat::Kind::Program {
                    script: None,
                    manager: 7,
                    category: chat::Category::Agent,
                    standing: chat::Standing::Suspended,
                };
                let roster = [
                    profile(7, "eddy", chat::Kind::User),
                    profile(8, "reviewer", chat::Kind::User),
                    profile(9, "idle", idle),
                ];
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
                Asked::Talk(conversations::Query::MessagesAroundAt { .. })
                    if world.refuse_messages.get() =>
                {
                    return Err(view::host::Error::new("refused", "the node is busy"));
                }
                Asked::Talk(conversations::Query::MessagesAroundAt {
                    at:
                        conversations::Address {
                            resource: conversations::Resource { id: channel_id, .. },
                            ..
                        },
                    seq,
                    page: asked,
                    ..
                }) => {
                    let half = asked.limit.unwrap_or(0) / 2;
                    Answer::Talk(conversations::Reply::Messages(
                        world
                            .rows
                            .borrow()
                            .iter()
                            .filter(|row| crate::message::room_id(row) == channel_id)
                            .filter(|row| row.seq + half >= seq && row.seq <= seq + half)
                            .cloned()
                            .collect(),
                    ))
                }
                Asked::Talk(conversations::Query::Followed {
                    resource: conversations::Resource { id: channel_id, .. },
                    roots,
                    ..
                }) => {
                    if world.refuse_followed.get() {
                        return Err(view::host::Error::new("refused", "the node is busy"));
                    }
                    world.asked_roots.borrow_mut().push(roots.clone());
                    let followed = world.followed.borrow();
                    let mut followed = followed.get(&channel_id).cloned().unwrap_or_default();
                    followed.direct |= ::chat::dm_peers(&channel_id).is_some();
                    followed.threads.retain(|(root, _)| roots.contains(root));
                    Answer::Talk(conversations::Reply::Followed(followed))
                }
                Asked::Talk(conversations::Query::Listening { .. }) => {
                    Answer::Talk(conversations::Reply::Listening(page(
                        (world.choices.borrow().iter())
                            .filter(|(_, choice)| **choice == Choice::All)
                            .map(|(room, _)| ::chat::room(room))
                            .collect(),
                    )))
                }
                Asked::Talk(conversations::Query::Notices { .. }) => {
                    Answer::Talk(conversations::Reply::Notices(page(
                        (world.choices.borrow().iter())
                            .filter_map(|(room, choice)| match choice {
                                Choice::Off => Some((::chat::room(room), Notices::Off)),
                                Choice::All | Choice::Mentions => None,
                            })
                            .collect(),
                    )))
                }
                Asked::Talk(conversations::Query::ReadCounts { .. })
                | Asked::Talk(conversations::Query::Unread { .. })
                    if world.refuse_unread.get() =>
                {
                    return Err(view::host::Error::new("refused", "the node is busy"));
                }
                Asked::Talk(conversations::Query::ReadCounts {
                    account,
                    places: rooms,
                }) => Answer::Talk(conversations::Reply::ReadCounts(
                    rooms
                        .into_iter()
                        .filter(|(resource, _)| !world.unreadable.borrow().contains(&resource.id))
                        .map(|(resource, position)| {
                            let channel_id = resource.id;
                            let held = world.rooms.borrow();
                            let head = held
                                .iter()
                                .find(|info| info.channel.id == channel_id)
                                .map_or(position.since, |info| info.head_seq);
                            let mut followed = (world.followed.borrow().get(&channel_id).cloned())
                                .unwrap_or_default();
                            followed.direct |= ::chat::dm_peers(&channel_id).is_some();
                            let choices = world.choices.borrow();
                            let choice = choices.get(&channel_id).copied().unwrap_or_default();
                            let rows = world.rows.borrow();
                            let unread: Vec<_> = rows
                                .iter()
                                .filter(|row| {
                                    crate::message::room_id(row) == channel_id
                                        && !position.has_read(row)
                                        && row.author != Principal::Account(account)
                                })
                                .collect();
                            conversations::ReadCount {
                                root_key: ::chat::room(&channel_id).key(),
                                to: head,
                                unread: unread.len() as u64,
                                meant: unread
                                    .iter()
                                    .filter(|row| {
                                        notification_reason(row, account, &followed, choice, true)
                                            .is_some()
                                    })
                                    .count() as u64,
                            }
                        })
                        .collect(),
                )),
                Asked::Talk(conversations::Query::Unread {
                    account,
                    places: rooms,
                }) => Answer::Talk(conversations::Reply::Unread(
                    rooms
                        .into_iter()
                        .map(|(resource, since)| {
                            let channel_id = resource.id;
                            let held = world.rooms.borrow();
                            let head = (held.iter())
                                .find(|info| info.channel.id == channel_id)
                                .map_or(0, |info| info.head_seq)
                                .max(since);
                            let mut followed = (world.followed.borrow().get(&channel_id).cloned())
                                .unwrap_or_default();
                            followed.direct |= ::chat::dm_peers(&channel_id).is_some();
                            let choices = world.choices.borrow();
                            let choice = choices.get(&channel_id).copied().unwrap_or_default();
                            let meant = (world.rows.borrow().iter())
                                .filter(|row| crate::message::room_id(row) == channel_id)
                                .filter(|row| row.seq > since && row.seq <= head)
                                .filter(|row| {
                                    notification_reason(row, account, &followed, choice, true)
                                        .is_some()
                                })
                                .count();
                            conversations::UnreadCount {
                                root_key: ::chat::room(&channel_id).key(),
                                to: head,
                                meant: meant as u64,
                            }
                        })
                        .collect(),
                )),
                Asked::Chat(Query::Seated { channel_ids, .. }) => Answer::Chat(Reply::Seated(
                    (channel_ids.into_iter())
                        .filter(|room| world.seats.borrow().contains(room))
                        .collect(),
                )),
                Asked::Chat(Query::Peer { .. }) => Answer::Chat(Reply::Peer(None)),
                query => panic!("unexpected chat query: {query:?}"),
            })
        });
    }

    fn start(&self, notifier: &mut TestNotifier<ChatNotices>) {
        notifier.start();
        let host = notifier.host();
        host.stream::<HostSession>().send(session());
        host.stream::<HostScreen>().send(Vec::new());
        notifier.run_until_parked();
    }

    fn keep(&self, key: &str, value: &BTreeMap<String, u64>) {
        self.kept
            .borrow_mut()
            .insert(key.into(), methods::encode(value));
    }

    fn post(&self, notifier: &mut TestNotifier<ChatNotices>, rows: Vec<MsgRow>) {
        for row in rows {
            for info in self.rooms.borrow_mut().iter_mut() {
                if info.channel.id == crate::message::room_id(&row) {
                    info.head_seq = info.head_seq.max(row.seq);
                }
            }
            let key = conversations::tables::HEADS.key(&row.root_key);
            self.rows.borrow_mut().push(row);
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

    fn archive(&self, notifier: &mut TestNotifier<ChatNotices>, room: &str) {
        for info in self.rooms.borrow_mut().iter_mut() {
            if info.channel.id == room {
                info.channel.archived = true;
            }
        }
        let key = chat::tables::CHANNELS.key(&room.to_owned());
        notifier
            .host()
            .stream::<Changes<chat::Chat>>()
            .send(Some(Change {
                height: 4,
                keys: vec![key],
            }));
        notifier.run_until_parked();
    }

    fn choose(&self, notifier: &mut TestNotifier<ChatNotices>, room: &str, choice: Choice) {
        self.choices.borrow_mut().insert(room.into(), choice);
        let key = conversations::tables::NOTICES.key(&(7_u64, room.to_owned()));
        notifier
            .host()
            .stream::<Changes<::conversations::Conversations>>()
            .send(Some(Change {
                height: 3,
                keys: vec![key],
            }));
        notifier.run_until_parked();
    }
}

fn meant(notifier: &mut TestNotifier<ChatNotices>) -> i64 {
    notifier.update(|notices, _| notices.meant())
}

fn posts(notifier: &TestNotifier<ChatNotices>) -> Vec<Notification> {
    (notifier.host().requests::<NotifyPostAbout>().into_iter())
        .map(|about| about.notice)
        .collect()
}

fn items(notifier: &TestNotifier<ChatNotices>) -> Vec<(String, String)> {
    (notifier.host().requests::<NotifyPostAbout>().into_iter())
        .map(|about| (about.item, about.title))
        .collect()
}

#[test]
fn what_is_meant_for_me_and_why() {
    let names = Names::default();
    let chain = "testnet-0a1b2c3d";
    let me = Mark::Mention(Principal::Account(3));
    let nowhere = Followed::default();
    let why = |row: &MsgRow, followed: &Followed| {
        notification_reason(row, 3, followed, Choice::Mentions, false)
    };

    let mention = row("design", 7, 5, said("@me", vec![me.clone()]));
    assert_eq!(why(&mention, &nowhere), Some(Why::Mention));
    let post = notice(&mention, Why::Mention, 3, "design", chain, &names);
    assert_eq!(post.title, "account 5 mentioned you");
    assert_eq!(post.tag, "#design");
    assert_eq!(post.link, "duck://testnet-0a1b2c3d/chat/design/7");

    let other = Mark::Mention(Principal::Account(4));
    let plain = |seq| row("design", seq, 5, said("hi", vec![]));
    assert_eq!(
        why(&row("design", 7, 5, said("@x", vec![other])), &nowhere),
        None
    );
    assert_eq!(
        why(&row("design", 7, 3, said("@me", vec![me])), &nowhere),
        None
    );
    assert_eq!(why(&plain(9), &nowhere), None);

    let direct = row("dm-3-5", 7, 5, said("hi", vec![]));
    let between = Followed {
        direct: true,
        ..Followed::default()
    };
    assert_eq!(why(&direct, &between), Some(Why::Direct));
    let direct = notice(&direct, Why::Direct, 3, "", chain, &names);
    assert_eq!(
        (direct.title.as_str(), direct.body.as_str()),
        ("account 5", "hi")
    );
    assert_eq!(
        why(&row("dm-4-5", 7, 5, said("hi", vec![])), &nowhere),
        None
    );

    let there = Followed {
        direct: false,
        room: Some(8),
        threads: vec![(10, 11)],
    };
    assert_eq!(
        why(&plain(9), &there),
        None,
        "a root in my room tells only at All"
    );
    let all = notification_reason(&plain(9), 3, &there, Choice::All, false);
    assert_eq!(all, Some(Why::Room));
    let post = notice(&plain(9), Why::Room, 3, "design", chain, &names);
    assert_eq!(post.title, "account 5 in #design");

    let answer = |seq, root| reply("design", seq, 5, root, said("done", vec![]));
    assert_eq!(why(&answer(12, 10), &there), Some(Why::Thread));
    assert_eq!(why(&answer(11, 10), &there), None);
    assert_eq!(why(&answer(12, 4), &there), None, "a thread I am not in");
    let post = notice(&answer(12, 10), Why::Thread, 3, "design", chain, &names);
    assert_eq!(post.title, "account 5 replied in a thread");
}

#[test]
fn a_choice_goes_over_where_i_am() {
    let me = Mark::Mention(Principal::Account(3));
    let there = Followed {
        direct: false,
        room: Some(0),
        threads: vec![(10, 10)],
    };
    let nowhere = Followed::default();
    let plain = row("design", 12, 5, said("hi", vec![]));
    let stranger = reply("design", 12, 5, 4, said("done", vec![]));
    let mine = reply("design", 12, 5, 10, said("done", vec![]));
    let mention = row("design", 12, 5, said("@me", vec![me]));
    let direct = row("dm-3-5", 12, 5, said("hi", vec![]));
    let why = |row: &MsgRow, followed: &Followed, choice| {
        notification_reason(row, 3, followed, choice, false)
    };

    let every = Choice::All;
    assert_eq!(why(&plain, &nowhere, every), Some(Why::Room));
    assert_eq!(why(&stranger, &nowhere, every), Some(Why::Room));
    assert_eq!(why(&mine, &there, every), Some(Why::Thread));

    let mentions = Choice::Mentions;
    assert_eq!(why(&plain, &there, mentions), None);
    assert_eq!(why(&mine, &there, mentions), Some(Why::Thread));
    assert_eq!(why(&mention, &there, mentions), Some(Why::Mention));
    let between = Followed {
        direct: true,
        ..there.clone()
    };
    assert_eq!(why(&direct, &between, mentions), Some(Why::Direct));

    let off = Choice::Off;
    for row in [&plain, &mine, &mention, &direct] {
        assert_eq!(why(row, &there, off), None, "{row:?}");
    }
}

#[test]
fn a_mention_with_no_pane_open_is_one_notice_and_the_badge_until_read() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("general", "General", 1)];
    world.rows.borrow_mut().push(mention("general", 1));
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    assert!(posts(&notifier).is_empty(), "history is not news");
    assert_eq!(meant(&mut notifier), 0);

    world.post(&mut notifier, vec![mention("general", 2)]);
    let posted = posts(&notifier);
    assert_eq!(posted.len(), 1, "{posted:?}");
    assert_eq!(
        (posted[0].title.as_str(), posted[0].body.as_str()),
        ("reviewer mentioned you", "@eddy")
    );
    assert_eq!(posted[0].tag, "#General");
    assert_eq!(posted[0].link, "duck://testnet-0a1b2c3d/chat/general/2");
    assert_eq!(meant(&mut notifier), 1);

    world.kept.borrow_mut().insert(
        "read-places/0102".into(),
        methods::encode(&BTreeMap::from([(
            "general".to_owned(),
            conversations::ReadPosition::at(2),
        )])),
    );
    notifier
        .host()
        .stream::<StoreChanges>()
        .send("read-places/0102".into());
    notifier.run_until_parked();
    assert_eq!(meant(&mut notifier), 0);
    assert_eq!(posts(&notifier).len(), 1);
}

#[test]
fn what_came_while_closed_stays_unread_and_only_what_comes_after_is_announced() {
    let world = World::default();
    world.keep("notified/0102", &BTreeMap::from([("general".into(), 1)]));
    world.keep(
        "reads/0102",
        &BTreeMap::from([("general".into(), 1), ("dm-7-8".into(), 0)]),
    );
    *world.rooms.borrow_mut() = vec![room("general", "General", 3), room("dm-7-8", "", 1)];
    world.rows.borrow_mut().extend([
        mention("general", 1),
        mention("general", 2),
        row("general", 3, 8, said("plain", vec![])),
        row("dm-7-8", 1, 8, said("hi", vec![])),
    ]);
    let mut notifier = world.notifier();
    notifier.start();
    notifier.host().stream::<HostSession>().send(Session {
        account: None,
        ..session()
    });
    notifier.host().stream::<HostScreen>().send(Vec::new());
    notifier.run_until_parked();
    assert!(posts(&notifier).is_empty(), "no account, nothing is meant");

    notifier.host().stream::<HostSession>().send(session());
    notifier.run_until_parked();
    assert!(posts(&notifier).is_empty(), "{:?}", posts(&notifier));
    assert_eq!(meant(&mut notifier), 2);

    world.post(&mut notifier, vec![mention("general", 4)]);
    let posted: Vec<String> = posts(&notifier).into_iter().map(|post| post.link).collect();
    assert_eq!(posted, ["duck://testnet-0a1b2c3d/chat/general/4"]);

    let mut relaunched = world.notifier();
    world.start(&mut relaunched);
    assert!(posts(&relaunched).is_empty(), "{:?}", posts(&relaunched));
    assert_eq!(meant(&mut relaunched), 3);
}

#[test]
fn a_room_on_screen_gets_no_notice() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("general", "General", 1), room("random", "Random", 0)];
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    let screen = notifier.host().stream::<HostScreen>();
    screen.send(vec!["general".into()]);
    notifier.run_until_parked();

    world.post(&mut notifier, vec![mention("general", 2)]);
    assert!(posts(&notifier).is_empty(), "{:?}", posts(&notifier));
    assert_eq!(meant(&mut notifier), 0);

    screen.send(Vec::new());
    notifier.run_until_parked();
    assert!(posts(&notifier).is_empty());
    assert_eq!(meant(&mut notifier), 0);

    world.post(&mut notifier, vec![mention("random", 1)]);
    assert_eq!(posts(&notifier).len(), 1);
    assert_eq!(meant(&mut notifier), 1);
}

#[test]
fn a_start_announces_no_room_from_before_it_and_tells_what_comes_after() {
    let world = World::default();
    let ids: Vec<String> = (0..20).map(|n| format!("c{n}")).collect();
    *world.rooms.borrow_mut() = ids.iter().map(|id| room(id, id, 1)).collect();
    world
        .rows
        .borrow_mut()
        .extend(ids.iter().map(|id| mention(id, 1)));
    world.keep(
        "notified/0102",
        &ids.iter().map(|id| (id.clone(), 0)).collect(),
    );
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    assert!(posts(&notifier).is_empty(), "{:?}", posts(&notifier));
    assert_eq!(meant(&mut notifier), ids.len() as i64);

    world.post(&mut notifier, vec![mention("c0", 2)]);
    let posted: Vec<String> = posts(&notifier).into_iter().map(|post| post.link).collect();
    assert_eq!(posted, ["duck://testnet-0a1b2c3d/chat/c0/2"]);
}

fn titles(notifier: &TestNotifier<ChatNotices>) -> Vec<String> {
    posts(notifier).into_iter().map(|post| post.title).collect()
}

#[test]
fn a_room_i_am_in_tells_me_of_its_timeline() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("general", "General", 2), room("random", "Random", 1)];
    world.rows.borrow_mut().extend([
        row("general", 1, 8, said("hi", vec![])),
        row("general", 2, 7, said("hello", vec![])),
        row("random", 1, 8, said("hi", vec![])),
    ]);
    world.followed.borrow_mut().insert(
        "general".into(),
        Followed {
            direct: false,
            room: Some(0),
            threads: Vec::new(),
        },
    );
    world
        .choices
        .borrow_mut()
        .insert("general".into(), Choice::All);
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    world.post(
        &mut notifier,
        vec![
            row("general", 3, 8, said("how are you", vec![])),
            reply("general", 4, 8, 1, said("an aside", vec![])),
            row("random", 2, 8, said("anyone?", vec![])),
        ],
    );
    assert_eq!(
        titles(&notifier),
        ["reviewer in #General", "reviewer in #General/thread/1"]
    );
    assert_eq!(posts(&notifier)[0].body, "how are you");
    assert_eq!(meant(&mut notifier), 2);
}

#[test]
fn a_thread_i_am_in_tells_me_of_every_reply() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("general", "General", 4)];
    world.rows.borrow_mut().extend([
        row("general", 1, 8, said("ship it?", vec![])),
        reply("general", 2, 7, 1, said("not yet", vec![])),
        mention("general", 3),
        row("general", 4, 8, said("lunch?", vec![])),
    ]);
    world.followed.borrow_mut().insert(
        "general".into(),
        Followed {
            direct: false,
            room: None,
            threads: vec![(1, 2), (3, 3)],
        },
    );
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    world.post(
        &mut notifier,
        vec![
            reply("general", 5, 8, 1, said("why not?", vec![])),
            reply("general", 6, 8, 3, said("see above", vec![])),
            reply("general", 7, 8, 4, said("noodles", vec![])),
            row("general", 8, 8, said("anyone?", vec![])),
        ],
    );
    assert_eq!(
        titles(&notifier),
        [
            "reviewer replied in a thread",
            "reviewer replied in a thread"
        ]
    );
    let links: Vec<String> = posts(&notifier).into_iter().map(|post| post.link).collect();
    assert_eq!(
        links,
        [
            "duck://testnet-0a1b2c3d/chat/general/5",
            "duck://testnet-0a1b2c3d/chat/general/6"
        ]
    );
    assert_eq!(meant(&mut notifier), 2);
    let asked = world.asked_roots.borrow().clone();
    assert!(asked.iter().all(|roots| roots.len() <= 3), "{asked:?}");
    assert!(asked.contains(&vec![1, 3, 4]), "{asked:?}");
}

#[test]
fn a_choice_counts_its_room_again() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("general", "General", 1)];
    world.rows.borrow_mut().push(row("general", 1, 8, say_hi()));
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    world.post(&mut notifier, vec![mention("general", 2)]);
    assert_eq!(meant(&mut notifier), 1);

    world.choose(&mut notifier, "general", Choice::Off);
    assert_eq!(meant(&mut notifier), 0);
    world.post(&mut notifier, vec![mention("general", 3)]);
    assert_eq!(posts(&notifier).len(), 1, "nothing from a room cut off");

    world.choose(&mut notifier, "general", Choice::All);
    assert_eq!(meant(&mut notifier), 2);
    assert_eq!(posts(&notifier).len(), 1);
    world.post(&mut notifier, vec![row("general", 4, 8, say_hi())]);
    assert_eq!(titles(&notifier)[1..], ["reviewer in #General"]);
}

#[test]
fn a_mention_waits_for_where_i_am_and_is_told_once_the_read_is_whole() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("general", "General", 0)];
    world.refuse_followed.set(true);
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    world.post(&mut notifier, vec![mention("general", 1)]);
    assert!(posts(&notifier).is_empty(), "{:?}", titles(&notifier));

    world.refuse_followed.set(false);
    world.post(&mut notifier, vec![mention("general", 2)]);
    assert_eq!(
        titles(&notifier),
        ["reviewer mentioned you", "reviewer mentioned you"]
    );
}

#[test]
fn a_read_whose_where_i_am_fails_leaves_a_followed_reply_to_the_next_head() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("general", "General", 1)];
    (world.rows.borrow_mut()).push(row("general", 1, 7, said("ship it?", vec![])));
    world.followed.borrow_mut().insert(
        "general".into(),
        Followed {
            direct: false,
            room: None,
            threads: vec![(1, 1)],
        },
    );
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    world.refuse_followed.set(true);
    let answer = reply("general", 2, 8, 1, said("why not?", vec![]));
    world.post(&mut notifier, vec![answer]);
    assert!(posts(&notifier).is_empty(), "{:?}", titles(&notifier));

    world.refuse_followed.set(false);
    world.post(&mut notifier, vec![row("general", 3, 8, say_hi())]);
    assert_eq!(titles(&notifier), ["reviewer replied in a thread"]);

    let mut relaunched = world.notifier();
    world.start(&mut relaunched);
    assert!(posts(&relaunched).is_empty(), "{:?}", titles(&relaunched));
}

#[test]
fn a_notice_names_a_person_and_a_suspended_agent() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("general", "General", 0)];
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    let at_me = || said("@eddy", vec![Mark::Mention(Principal::Account(7))]);
    world.post(
        &mut notifier,
        vec![row("general", 1, 8, at_me()), row("general", 2, 9, at_me())],
    );
    assert_eq!(
        titles(&notifier),
        ["reviewer mentioned you", "idle (suspended) mentioned you"]
    );
}

#[test]
fn a_roster_that_would_not_read_is_read_again_before_any_notice() {
    let world = World::default();
    world.keep("notified/0102", &BTreeMap::from([("general".into(), 0)]));
    *world.rooms.borrow_mut() = vec![room("general", "General", 0)];
    world.refuse_accounts.set(true);
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    world.post(&mut notifier, vec![mention("general", 1)]);
    assert!(posts(&notifier).is_empty(), "{:?}", posts(&notifier));

    world.refuse_accounts.set(false);
    world.post(&mut notifier, vec![mention("general", 2)]);
    assert_eq!(
        titles(&notifier),
        ["reviewer mentioned you", "reviewer mentioned you"]
    );
}

fn say_hi() -> Vec<Block> {
    said("hi", vec![])
}

#[test]
fn a_message_reads_its_room_alone_and_not_the_channel_list() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("design", "Design", 0), room("general", "General", 1)];
    world.rows.borrow_mut().push(mention("general", 1));
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    let asked = |notifier: &TestNotifier<ChatNotices>| {
        let asked = notifier.host().requests::<Ask<chat::Chat>>();
        let lists = asked
            .iter()
            .filter(|query| matches!(query, Query::Channels { .. }));
        let rooms = asked.iter().filter_map(|query| match query {
            Query::Channel { channel_id } => Some(channel_id.clone()),
            _ => None,
        });
        (lists.count(), rooms.collect::<Vec<_>>())
    };
    assert_eq!(asked(&notifier), (1, Vec::new()));
    world.post(&mut notifier, vec![mention("general", 2)]);
    assert_eq!(asked(&notifier), (1, Vec::new()));
    let heads = notifier
        .host()
        .requests::<Ask<::conversations::Conversations>>();
    let general = conversations::Query::Heads {
        resources: vec![::chat::room("general")],
    };
    assert!(heads.contains(&general), "{heads:?}");
    assert_eq!(posts(&notifier).len(), 1, "the new mention is announced");
    notifier.host().stream::<Changes<chat::Chat>>().send(None);
    notifier.run_until_parked();
    assert_eq!(asked(&notifier).0, 2);
}

#[test]
fn a_relaunch_counts_every_room_in_one_read_and_reads_no_message() {
    let world = World::default();
    let ids: Vec<String> = (0..12).map(|n| format!("c{n}")).collect();
    *world.rooms.borrow_mut() = ids.iter().map(|id| room(id, id, 3)).collect();
    for id in &ids {
        let rows = [mention(id, 1), mention(id, 2), row(id, 3, 8, say_hi())];
        world.rows.borrow_mut().extend(rows);
    }
    world.keep(
        "notified/0102",
        &ids.iter().map(|id| (id.clone(), 3)).collect(),
    );
    world.keep(
        "reads/0102",
        &ids.iter().map(|id| (id.clone(), 0)).collect(),
    );
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    let asked = notifier
        .host()
        .requests::<Ask<::conversations::Conversations>>();
    let read = asked
        .iter()
        .filter(|query| matches!(query, conversations::Query::MessagesAroundAt { .. }))
        .count();
    let counts: Vec<usize> = (asked.iter())
        .filter_map(|query| match query {
            conversations::Query::ReadCounts { places: rooms, .. } => Some(rooms.len()),
            _ => None,
        })
        .collect();
    assert_eq!(read, 0, "messages read to count them");
    assert_eq!(counts, [ids.len()], "not one count for every room");
    assert!(posts(&notifier).is_empty(), "announced before");
    assert_eq!(meant(&mut notifier), 2 * ids.len() as i64);
}

#[test]
fn a_room_the_count_leaves_out_is_asked_once_and_never_told() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![
        room("general", "General", 1),
        room("dm-1-2", "ada and bo", 1),
    ];
    world.rows.borrow_mut().push(row("general", 1, 8, say_hi()));
    world.rows.borrow_mut().push(mention("dm-1-2", 1));
    world.unreadable.borrow_mut().push("dm-1-2".into());
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    let asked_for = |notifier: &TestNotifier<ChatNotices>| {
        let asked = notifier
            .host()
            .requests::<Ask<::conversations::Conversations>>();
        let counted = asked.iter().filter(|query| match query {
            conversations::Query::ReadCounts { places: rooms, .. } => {
                rooms.iter().any(|(room, _)| room.id == "dm-1-2")
            }
            _ => false,
        });
        counted.count()
    };
    assert_eq!(asked_for(&notifier), 1);
    world.post(&mut notifier, vec![row("general", 2, 8, say_hi())]);
    world.post(&mut notifier, vec![mention("dm-1-2", 2)]);
    assert_eq!(asked_for(&notifier), 1, "the left-out room is asked again");
    assert!(posts(&notifier).is_empty(), "a left-out room is told");
}

#[test]
fn a_message_meant_for_no_one_here_reads_no_message() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("general", "General", 1)];
    world.rows.borrow_mut().push(row("general", 1, 8, say_hi()));
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    let reads = |notifier: &TestNotifier<ChatNotices>| {
        let asked = notifier
            .host()
            .requests::<Ask<::conversations::Conversations>>();
        let read = asked.iter().filter(|query| {
            matches!(
                query,
                conversations::Query::MessagesAroundAt { .. }
                    | conversations::Query::Followed { .. }
            )
        });
        let counted = asked
            .iter()
            .filter(|query| matches!(query, conversations::Query::ReadCounts { .. }));
        (read.count(), counted.count())
    };
    let (read, counted) = reads(&notifier);
    world.post(&mut notifier, vec![row("general", 2, 8, say_hi())]);
    assert_eq!(
        reads(&notifier),
        (read, counted + 1),
        "counted, and nothing meant: no message read"
    );
    assert!(posts(&notifier).is_empty());
    world.post(&mut notifier, vec![mention("general", 3)]);
    assert_eq!(reads(&notifier).0, read + 2, "a mention is read and told");
    assert_eq!(posts(&notifier).len(), 1);
}

#[test]
fn a_read_that_fails_leaves_its_notice_to_the_next_head() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("general", "General", 0)];
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    world.refuse_messages.set(true);
    world.post(&mut notifier, vec![mention("general", 1)]);
    assert!(posts(&notifier).is_empty(), "{:?}", posts(&notifier));

    world.refuse_messages.set(false);
    world.post(&mut notifier, vec![mention("general", 2)]);
    world.refuse_messages.set(true);
    world.post(&mut notifier, vec![mention("general", 3)]);
    world.refuse_messages.set(false);
    world.post(&mut notifier, vec![mention("general", 4)]);
    let links: Vec<String> = posts(&notifier).into_iter().map(|post| post.link).collect();
    assert_eq!(
        links,
        [
            "duck://testnet-0a1b2c3d/chat/general/1",
            "duck://testnet-0a1b2c3d/chat/general/2",
            "duck://testnet-0a1b2c3d/chat/general/3",
            "duck://testnet-0a1b2c3d/chat/general/4"
        ]
    );
}

#[test]
fn a_reconnect_starts_from_the_present_and_leaves_the_cut_read_unread() {
    let world = World::default();
    world.keep("notified/0102", &BTreeMap::from([("general".into(), 0)]));
    *world.rooms.borrow_mut() = vec![room("general", "General", 0)];
    let mut notifier = world.notifier();
    let host = notifier.host();
    world.start(&mut notifier);
    host.never::<Ask<chat::Chat>>();
    host.never::<Ask<::conversations::Conversations>>();
    host.never::<Ask<::conversations::Conversations>>();
    world.post(&mut notifier, vec![mention("general", 1)]);
    let reading = |host: &FakeHost| {
        (host
            .requests::<Ask<::conversations::Conversations>>()
            .iter())
        .any(|query| matches!(query, conversations::Query::MessagesAroundAt { .. }))
    };
    let mut asked = 0;
    while !reading(&host) {
        let now = host.requests::<Ask<chat::Chat>>().len()
            + (host.requests::<Ask<::conversations::Conversations>>()).len();
        assert!(
            now > asked,
            "the notifier stopped before reading the mention"
        );
        asked = now;
        world.answer(&host);
        host.answer_held::<Ask<chat::Chat>>();
        host.answer_held::<Ask<::conversations::Conversations>>();
        host.never::<Ask<chat::Chat>>();
        host.never::<Ask<::conversations::Conversations>>();
        host.never::<Ask<::conversations::Conversations>>();
        notifier.run_until_parked();
    }
    assert!(posts(&notifier).is_empty(), "the read is still out");

    world.answer(&host);
    let feed = host.stream::<HostSession>();
    feed.send(Session {
        connected: false,
        ..session()
    });
    notifier.run_until_parked();
    feed.send(session());
    notifier.run_until_parked();
    assert!(posts(&notifier).is_empty(), "{:?}", titles(&notifier));
    assert_eq!(meant(&mut notifier), 1);
}

#[test]
fn what_arrives_while_disconnected_stays_unread_and_is_not_announced() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("general", "General", 0)];
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    let feed = notifier.host().stream::<HostSession>();
    feed.send(Session {
        connected: false,
        ..session()
    });
    notifier.run_until_parked();
    world.post(
        &mut notifier,
        (1..=5).map(|seq| mention("general", seq)).collect(),
    );
    feed.send(session());
    notifier.run_until_parked();
    assert!(posts(&notifier).is_empty(), "{:?}", titles(&notifier));
    assert_eq!(meant(&mut notifier), 5);

    world.post(&mut notifier, vec![mention("general", 6)]);
    let posted: Vec<String> = posts(&notifier).into_iter().map(|post| post.link).collect();
    assert_eq!(posted, ["duck://testnet-0a1b2c3d/chat/general/6"]);
}

#[test]
fn a_seat_signed_back_into_starts_from_the_present() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("general", "General", 0)];
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    world.post(&mut notifier, vec![mention("general", 1)]);
    assert_eq!(posts(&notifier).len(), 1);

    let feed = notifier.host().stream::<HostSession>();
    feed.send(Session {
        account: None,
        ..session()
    });
    notifier.run_until_parked();
    world.post(&mut notifier, vec![mention("general", 2)]);
    feed.send(session());
    notifier.run_until_parked();
    assert_eq!(posts(&notifier).len(), 1, "{:?}", titles(&notifier));

    world.post(&mut notifier, vec![mention("general", 3)]);
    assert_eq!(posts(&notifier).len(), 2, "{:?}", titles(&notifier));
}

#[test]
fn a_room_never_opened_here_keeps_its_badge_across_a_relaunch() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("general", "General", 1)];
    world.rows.borrow_mut().push(row("general", 1, 8, say_hi()));
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    world.post(&mut notifier, vec![mention("general", 2)]);
    assert_eq!(posts(&notifier).len(), 1);
    assert_eq!(meant(&mut notifier), 1);

    let mut relaunched = world.notifier();
    world.start(&mut relaunched);
    assert!(posts(&relaunched).is_empty(), "announced once");
    assert_eq!(meant(&mut relaunched), 1);
}

#[test]
fn a_count_that_does_not_answer_still_reads_the_new_messages() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("general", "General", 0)];
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    world.refuse_unread.set(true);
    world.post(&mut notifier, vec![mention("general", 1)]);
    assert_eq!(posts(&notifier).len(), 1, "told without its count");
}

#[test]
fn a_reply_in_an_unopened_thread_of_the_visible_room_notifies() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("general", "General", 1)];
    world.followed.borrow_mut().insert(
        "general".into(),
        Followed {
            direct: false,
            room: None,
            threads: vec![(1, 1)],
        },
    );
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    notifier
        .host()
        .stream::<HostScreen>()
        .send(vec!["general".into()]);
    notifier.run_until_parked();
    world.post(
        &mut notifier,
        vec![reply(
            "general",
            2,
            8,
            1,
            said("a reply without a mention", vec![]),
        )],
    );
    assert_eq!(titles(&notifier), ["reviewer replied in a thread"]);
    assert_eq!(meant(&mut notifier), 1);
}

#[test]
fn a_thread_route_suppresses_only_that_threads_replies() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("general", "General", 1)];
    world.followed.borrow_mut().insert(
        "general".into(),
        Followed {
            direct: false,
            room: None,
            threads: vec![(1, 1), (2, 1)],
        },
    );
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    let screen = notifier.host().stream::<HostScreen>();
    screen.send(vec!["general/1".into()]);
    notifier.run_until_parked();
    world.post(&mut notifier, vec![reply("general", 2, 8, 1, say_hi())]);
    assert!(posts(&notifier).is_empty());
    assert_eq!(meant(&mut notifier), 0);
    world.post(&mut notifier, vec![reply("general", 3, 8, 2, say_hi())]);
    assert_eq!(posts(&notifier).len(), 1);
    world.post(&mut notifier, vec![mention("general", 4)]);
    assert_eq!(posts(&notifier).len(), 2);
    screen.send(Vec::new());
    notifier.run_until_parked();
    assert_eq!(meant(&mut notifier), 2);
}

#[test]
fn a_thread_reply_from_before_the_start_stays_counted_and_is_not_announced() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("general", "General", 3)];
    world.rows.borrow_mut().extend([
        reply("general", 2, 8, 1, say_hi()),
        row("general", 3, 8, say_hi()),
    ]);
    world.followed.borrow_mut().insert(
        "general".into(),
        Followed {
            direct: false,
            room: None,
            threads: vec![(1, 1)],
        },
    );
    world.keep("reads/0102", &BTreeMap::from([("general".into(), 3)]));
    world.keep("notified/0102", &BTreeMap::from([("general".into(), 1)]));
    let mut position = conversations::ReadPosition::at(1);
    position.advance(None, 3);
    world.kept.borrow_mut().insert(
        "read-places/0102".into(),
        methods::encode(&BTreeMap::from([("general".to_owned(), position)])),
    );
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    assert!(posts(&notifier).is_empty(), "{:?}", titles(&notifier));
    assert_eq!(meant(&mut notifier), 1);
}

#[test]
fn archiving_a_room_takes_down_its_standing_notices() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("general", "General", 1), room("other", "Other", 0)];
    world.rows.borrow_mut().push(mention("general", 1));
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    let at_eddy = said("@eddy", vec![Mark::Mention(Principal::Account(7))]);
    world.post(
        &mut notifier,
        vec![mention("general", 2), reply("general", 3, 8, 2, at_eddy)],
    );
    let tags: Vec<String> = (posts(&notifier).into_iter())
        .map(|post| post.tag)
        .collect();
    assert_eq!(tags, ["#General", "#General/thread/2"]);
    assert!(notifier.host().requests::<NotifySeen>().is_empty());
    world.archive(&mut notifier, "other");
    assert!(
        notifier.host().requests::<NotifySeen>().is_empty(),
        "another room's archive took nothing down"
    );
    world.archive(&mut notifier, "general");
    assert_eq!(
        notifier.host().requests::<NotifySeen>(),
        ["#General", "#General/thread/2"]
    );
    assert_eq!(posts(&notifier).len(), 2);
}

#[test]
fn a_message_landing_with_its_rooms_archive_raises_nothing() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("general", "General", 1)];
    world.rows.borrow_mut().push(mention("general", 1));
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    world.post(&mut notifier, vec![mention("general", 2)]);
    for info in world.rooms.borrow_mut().iter_mut() {
        info.head_seq = 3;
        info.channel.archived = true;
    }
    world.rows.borrow_mut().push(mention("general", 3));
    let keys = vec![
        conversations::tables::HEADS.key(&::chat::room("general").key()),
        chat::tables::CHANNELS.key(&"general".to_owned()),
    ];
    notifier
        .host()
        .stream::<Changes<chat::Chat>>()
        .send(Some(Change { height: 4, keys }));
    notifier.run_until_parked();
    let tags: Vec<String> = (posts(&notifier).into_iter())
        .map(|post| post.tag)
        .collect();
    assert_eq!(tags, ["#General"], "a banner raised for an archived room");
    assert_eq!(notifier.host().requests::<NotifySeen>(), ["#General"]);
}

#[test]
fn a_room_mention_calls_whoever_is_in_the_room_and_here_only_from_the_app() {
    let names = Names::default();
    let there = Followed {
        direct: false,
        room: Some(0),
        threads: Vec::new(),
    };
    let nowhere = Followed::default();
    let called = |mention: conversations::RoomMention| {
        let word = format!("@{}", mention.word());
        row(
            "design",
            12,
            5,
            said(&word, vec![Mark::RoomMention(mention)]),
        )
    };
    let why = |row: &MsgRow, followed: &Followed, choice, in_app| {
        notification_reason(row, 3, followed, choice, in_app)
    };
    let mentions = Choice::Mentions;
    let off = Choice::Off;
    let at_channel = Why::RoomMention(conversations::RoomMention::Channel);
    let channel = called(conversations::RoomMention::Channel);
    assert_eq!(why(&channel, &there, mentions, false), Some(at_channel));
    assert_eq!(why(&channel, &nowhere, mentions, false), None);
    assert_eq!(why(&channel, &there, off, true), None);
    let post = notice(
        &channel,
        at_channel,
        3,
        "design",
        "testnet-0a1b2c3d",
        &names,
    );
    assert_eq!(post.title, "account 5 mentioned @channel");

    let at_here = Why::RoomMention(conversations::RoomMention::Here);
    let here = called(conversations::RoomMention::Here);
    assert_eq!(why(&here, &there, mentions, true), Some(at_here));
    assert_eq!(why(&here, &there, mentions, false), None);
    assert_eq!(why(&here, &there, Choice::All, false), Some(Why::Room));
    let agents = called(conversations::RoomMention::Agents);
    assert_eq!(why(&agents, &there, mentions, true), None);
}

#[test]
fn here_reaches_the_reader_at_the_screen_only_for_what_arrives_while_it_runs() {
    let there = Followed {
        direct: false,
        room: Some(0),
        threads: Vec::new(),
    };
    let here = |seq| {
        let marks = vec![Mark::RoomMention(conversations::RoomMention::Here)];
        row("design", seq, 5, said("@here", marks))
    };
    let rows = [here(11), here(12)];
    let told = |reader: &Reader| {
        let meant = reader.meant_rows("design", &rows, (0, 12), 3, &there);
        (meant.into_iter())
            .map(|(row, why)| (row.seq, why))
            .collect::<Vec<_>>()
    };
    let at_screen = Reader {
        at_screen: true,
        in_app_since: Some(BTreeMap::from([("design".to_owned(), 11)])),
        ..Reader::default()
    };
    let at_here = Why::RoomMention(conversations::RoomMention::Here);
    assert_eq!(told(&at_screen), [(12, at_here)]);
    let recipient = Reader::default();
    assert_eq!(told(&recipient), []);
}

#[test]
fn a_notice_names_its_room_as_the_item_it_is_about() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("general", "General", 0)];
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    let at_me = said("@eddy", vec![Mark::Mention(Principal::Account(7))]);
    world.post(&mut notifier, vec![row("general", 1, 8, at_me)]);
    assert_eq!(
        items(&notifier),
        [("general".to_owned(), "#General".to_owned())]
    );
    assert!(
        (notifier.host().requests::<methods::NotifyPost>()).is_empty(),
        "no notice goes out before the host says whether it takes notify.about"
    );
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
fn an_open_list_ask_is_answered_again_as_its_seats_and_meant_rooms_move_until_it_closes() {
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

    world.post(&mut notifier, vec![mention("random", 1)]);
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
fn a_level_ask_is_answered_from_the_tree_the_flat_list_is_read_from() {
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
        "the flat list is the tree's rooms in order, as before"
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
                FolderRow::Folder {
                    path: "jobs".into(),
                    title: "jobs".into(),
                    own: Some("jobs".into()),
                },
            ],
            more: false,
        })),
        "the top holds a folder where its first room stood, its own room as its row"
    );
    assert_eq!(
        last(3),
        Some(FolderListing::Page(FolderPage {
            rows: vec![FolderRow::Item(item("jobs-1", "#j-1"))],
            more: true,
        })),
        "a folder's level holds its rooms by the name after the folder, up to its limit"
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
