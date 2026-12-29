//! Chat's notifier against a fake host and a fake device store: the lists and titles it answers
//! the sidebar, read from the names and rooms.
use super::*;
use crate::tests::{Answer, Asked, answer_both};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use chat::{ChannelRow, PageResponse, PostPolicy, Principal, Query, Reply};
use identity::Identity;
use view::methods::{self, HostSession, KeepDevice, Query as Ask, Session, StoreGet, StoreSet};
use view::testing::{FakeHost, TestNotifier};

fn page<T>(items: Vec<T>) -> PageResponse<T> {
    PageResponse {
        height: 1,
        items,
        next: None,
    }
}

fn room(id: &str, name: &str) -> ChannelInfo {
    ChannelInfo {
        channel: ChannelRow {
            id: id.into(),
            name: name.into(),
            created_at: 0,
            post_policy: PostPolicy::Open,
            owner: Principal::Account(9),
            archived: false,
        },
        meta: Default::default(),
        seated: false,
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
    unlisted: Rc<RefCell<Vec<ChannelInfo>>>,
    refuse_unlisted: Rc<Cell<bool>>,
    seats: Rc<RefCell<Vec<String>>>,
    heads: Rc<RefCell<BTreeMap<String, u64>>>,
    refuse_heads: Rc<Cell<bool>>,
}

impl World {
    fn notifier(&self) -> TestNotifier<ChatNotices> {
        let notifier = TestNotifier::new();
        let host = notifier.host();
        self.answer(&host);
        // this device's place among its account's others is `tests/device.rs`'
        host.is_older_than::<KeepDevice>();
        let _ = host.stream::<methods::WatchReadParts>();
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
        host.handle::<Ask<Identity>>(move |query| {
            if world.refuse_accounts.get() {
                return Err(view::host::Error::new("refused", "the node is busy"));
            }
            let name = |number| match number {
                7 => "eddy".to_owned(),
                8 => "reviewer".to_owned(),
                12 => "Mina Park".to_owned(),
                other => format!("account {other}"),
            };
            identity::mock::people(name, &query)
                .ok_or_else(|| panic!("unexpected identity query: {query:?}"))
        });
        let world = self.clone();
        answer_both(host, move |query| {
            Ok(match query {
                Asked::Talk(conversations::Query::Heads { .. }) if world.refuse_heads.get() => {
                    return Err(view::host::Error::new("refused", "not now"));
                }
                Asked::Talk(conversations::Query::Heads { resources }) => {
                    let heads = world.heads.borrow();
                    let head = |resource: conversations::Resource| {
                        let head = *heads.get(&resource.id)?;
                        Some((resource, head))
                    };
                    let heads = resources.into_iter().filter_map(head).collect();
                    Answer::Talk(conversations::Reply::Heads(heads))
                }
                Asked::Chat(Query::Rooms { reader: None, .. }) if world.refuse_unlisted.get() => {
                    return Err(view::host::Error::new("refused", "the node is busy"));
                }
                Asked::Chat(Query::Rooms { reader, .. }) => {
                    let mut rooms = world.rooms.borrow().clone();
                    if reader.is_none() {
                        rooms.extend(world.unlisted.borrow().iter().cloned());
                    }
                    for room in &mut rooms {
                        room.seated = world.seats.borrow().contains(&room.channel.id);
                    }
                    Answer::Rooms(page(rooms))
                }
                Asked::Chat(Query::Peer { .. }) => Answer::Chat(Reply::Peer(None)),
                Asked::Talk(conversations::Query::SpokenAt { .. }) => {
                    Answer::Talk(conversations::Reply::SpokenAt(Vec::new()))
                }
                query => panic!("unexpected query: {query:?}"),
            })
        });
    }

    fn start(&self, notifier: &mut TestNotifier<ChatNotices>) {
        notifier.start();
        notifier.host().stream::<HostSession>().send(session());
        notifier.run_until_parked();
    }

    fn moved(&self, notifier: &mut TestNotifier<ChatNotices>) {
        notifier.host().stand::<chat::Chat>().moved();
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
    *world.rooms.borrow_mut() = vec![room("general", "General"), room("random", "Random")];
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

    *world.seats.borrow_mut() = vec!["general".into(), "random".into()];
    world.moved(&mut notifier);
    let told = answered(&notifier);
    assert_eq!(told.len(), 2, "{told:?}");
    assert_eq!(
        listed(&told[1].1),
        vec!["general".to_owned(), "random".to_owned()]
    );

    asks.send(methods::ListAsked::Closed { ask: 1 });
    notifier.run_until_parked();
    *world.seats.borrow_mut() = vec!["random".into()];
    world.moved(&mut notifier);
    assert_eq!(answered(&notifier).len(), 2);
}

#[test]
fn a_list_ask_whose_names_will_not_read_is_answered_failed() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("dm-7-8", "dm")];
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
        room("general", "General"),
        room("jobs", "jobs"),
        room("jobs-1", "jobs/j-1"),
        room("jobs-2", "jobs / j-2"),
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
        ..ListRow::default()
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
    *world.seats.borrow_mut() = vec!["general".into()];
    world.moved(&mut notifier);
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
    *world.rooms.borrow_mut() = vec![room("general", "General"), room("random", "Random")];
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
        ..ListRow::default()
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
    world.moved(&mut notifier);
    assert_eq!(
        titles_told(&notifier).last(),
        Some(&TitleAnswer {
            ask: 1,
            rows: vec![row("general", "#Lobby"), row("general/5", "#Lobby")],
        })
    );
}

#[test]
fn a_direct_room_nobody_wrote_in_yet_is_titled_by_its_person_once_they_are_named() {
    use methods::{ListRow, TitleAnswer, TitleAsked};
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("dm-7-8", "dm")];
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    let asks = notifier.host().stream::<methods::WatchTitleAsks>();
    let opens = |ask: u64, room: &str| {
        asks.send(TitleAsked::Open {
            ask,
            items: vec![room.into()],
        })
    };
    let titled = |ask: u64, room: &str, title: &str| TitleAnswer {
        ask,
        rows: vec![ListRow {
            item: room.into(),
            title: title.into(),
            ..ListRow::default()
        }],
    };
    opens(1, "dm-7-12");
    notifier.run_until_parked();
    let mut so_far = vec![titled(1, "dm-7-12", "Mina Park")];
    assert_eq!(titles_told(&notifier), so_far);

    world.refuse_accounts.set(true);
    opens(2, "dm-7-13");
    notifier.run_until_parked();
    assert_eq!(titles_told(&notifier), so_far, "nobody said who 13 is");
    opens(3, "dm-7-8");
    notifier.run_until_parked();
    so_far.push(titled(3, "dm-7-8", "reviewer"));
    assert_eq!(titles_told(&notifier), so_far, "who 8 is was said before");

    world.refuse_accounts.set(false);
    notifier.host().stand::<Identity>().moved();
    notifier.run_until_parked();
    so_far.push(titled(2, "dm-7-13", "account 13"));
    assert_eq!(titles_told(&notifier), so_far, "13 was said at last");
}

fn endings_told(notifier: &TestNotifier<ChatNotices>) -> Vec<methods::EndedAnswer> {
    notifier.host().requests::<methods::AnswerEnded>()
}

#[test]
fn an_ending_ask_is_told_a_room_and_its_threads_once_the_room_is_archived() {
    use methods::{EndedAnswer, TitleAsked};
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("jobs", "jobs/j-1"), room("random", "Random")];
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    let asks = notifier.host().stream::<methods::WatchEndingAsks>();
    asks.send(TitleAsked::Open {
        ask: 1,
        items: vec!["jobs".into(), "jobs/5".into(), "random".into()],
    });
    notifier.run_until_parked();
    let told = |items: &[&str]| EndedAnswer {
        ask: 1,
        items: items.iter().map(|item| (*item).to_owned()).collect(),
    };
    let mut so_far = vec![told(&[])];
    assert_eq!(endings_told(&notifier), so_far, "no room asked is archived");
    for (is_archived, ended) in [(true, &["jobs", "jobs/5"] as &[&str]), (false, &[])] {
        for info in world.rooms.borrow_mut().iter_mut() {
            info.channel.archived = is_archived & (info.channel.id == "jobs");
        }
        world.moved(&mut notifier);
        so_far.push(told(ended));
        assert_eq!(
            endings_told(&notifier),
            so_far,
            "the room and its thread end together, and are there again together"
        );
    }
}

#[test]
fn a_room_whose_read_was_refused_is_told_neither_untitled_nor_going_on() {
    use methods::{EndedAnswer, ListRow, TitleAnswer, TitleAsked};
    let world = World::default();
    let mut jobs = room("jobs", "jobs/j-1");
    jobs.channel.archived = true;
    *world.rooms.borrow_mut() = vec![room("general", "General")];
    *world.unlisted.borrow_mut() = vec![room("far", "Far"), jobs];
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    let titles = notifier.host().stream::<methods::WatchTitleAsks>();
    let endings = notifier.host().stream::<methods::WatchEndingAsks>();
    let ask = |ask: u64, items: &[&str]| {
        let items: Vec<String> = items.iter().map(|item| (*item).to_owned()).collect();
        let opened = || TitleAsked::Open {
            ask,
            items: items.clone(),
        };
        titles.send(opened());
        endings.send(opened());
    };
    let titled = |ask: u64, rows: &[(&str, &str)]| TitleAnswer {
        ask,
        rows: (rows.iter())
            .map(|(item, title)| ListRow {
                item: (*item).into(),
                title: (*title).into(),
                ..ListRow::default()
            })
            .collect(),
    };
    let ended = |ask: u64, items: &[&str]| EndedAnswer {
        ask,
        items: items.iter().map(|item| (*item).to_owned()).collect(),
    };
    ask(1, &["far"]);
    notifier.run_until_parked();
    let (so_far, over) = (vec![titled(1, &[("far", "#Far")])], vec![ended(1, &[])]);
    assert_eq!(titles_told(&notifier), so_far);
    assert_eq!(endings_told(&notifier), over);

    world.refuse_unlisted.set(true);
    ask(2, &["general", "jobs"]);
    notifier.run_until_parked();
    assert_eq!(titles_told(&notifier), so_far, "jobs was not read");
    assert_eq!(endings_told(&notifier), over, "jobs was not read");

    world.refuse_unlisted.set(false);
    ask(3, &["gone"]);
    notifier.run_until_parked();
    let read = titled(2, &[("general", "#General"), ("jobs", "#jobs/j-1")]);
    assert_eq!(
        titles_told(&notifier),
        [so_far, vec![read, titled(3, &[])]].concat()
    );
    assert_eq!(
        endings_told(&notifier),
        [over, vec![ended(2, &["jobs"]), ended(3, &[])]].concat()
    );
}

#[test]
fn a_message_anywhere_asks_for_no_room_and_answers_no_list_again() {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("general", "General"), room("random", "Random")];
    *world.seats.borrow_mut() = vec!["general".into()];
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    let asks = notifier.host().stream::<methods::WatchListAsks>();
    asks.send(methods::ListAsked::Open { ask: 1, limit: 10 });
    notifier.run_until_parked();
    let asked = |notifier: &TestNotifier<ChatNotices>| {
        let chat = notifier.host().requests::<Ask<chat::Chat>>();
        (chat.len(), answered(notifier).len())
    };
    let before = asked(&notifier);
    assert_eq!(before.1, 1);
    for _ in 0..3 {
        (notifier.host().stand::<::conversations::Conversations>()).moved();
        notifier.run_until_parked();
        assert_eq!(asked(&notifier), before);
    }
}

fn followed(notifier: &TestNotifier<ChatNotices>) -> Vec<Vec<String>> {
    let followed = notifier.host().requests::<methods::WatchReadParts>();
    (followed.into_iter())
        .map(|parts| parts.into_iter().map(|part| part.conversation).collect())
        .collect()
}

fn begun(notifier: &TestNotifier<ChatNotices>) -> Vec<(String, u64)> {
    let begun = notifier.host().requests::<methods::StartReadDisplay>();
    (begun.into_iter().flatten())
        .map(|start| (start.conversation, start.display_after))
        .collect()
}

fn key(room: &str) -> String {
    crate::read::place_key(room)
}

fn read_to(read_to: Option<u64>) -> methods::PartRead {
    methods::PartRead {
        read_to,
        ..Default::default()
    }
}

fn a_world_of_two_rooms() -> World {
    let world = World::default();
    *world.rooms.borrow_mut() = vec![room("general", "General"), room("random", "Random")];
    let heads = [("general", 7), ("random", 4)];
    let heads = heads.map(|(room, head)| (room.to_owned(), head));
    *world.heads.borrow_mut() = BTreeMap::from(heads);
    world
}

#[test]
fn a_room_never_read_begins_at_its_newest_message_once_and_a_read_one_where_it_was_read() {
    let world = a_world_of_two_rooms();
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    assert_eq!(followed(&notifier), [vec![key("general"), key("random")]]);
    let feed = notifier.host().stream::<methods::WatchReadParts>();
    feed.send(vec![read_to(None), read_to(Some(2))]);
    notifier.run_until_parked();
    assert_eq!(begun(&notifier), [(key("general"), 7)]);
    world.moved(&mut notifier);
    assert_eq!(followed(&notifier).len(), 1, "both rooms have begun");
    world.rooms.borrow_mut().push(room("ideas", "Ideas"));
    world.moved(&mut notifier);
    assert_eq!(followed(&notifier)[1..], [vec![key("ideas")]]);
    feed.send(vec![read_to(None)]);
    notifier.run_until_parked();
    let begins = [(key("general"), 7), (key("ideas"), 0)];
    assert_eq!(begun(&notifier), begins, "nobody wrote in it yet");
    let told = notifier.host().requests::<methods::TellShown>();
    assert!(told.is_empty(), "nothing listed is read: {told:?}");
}

#[test]
fn heads_a_node_refused_are_asked_for_again_as_the_list_lands_and_by_nothing_else() {
    let world = a_world_of_two_rooms();
    world.refuse_heads.set(true);
    let mut notifier = world.notifier();
    world.start(&mut notifier);
    let unread = |notifier: &mut TestNotifier<ChatNotices>| {
        let feed = notifier.host().stream::<methods::WatchReadParts>();
        feed.send(vec![read_to(None), read_to(None)]);
        notifier.run_until_parked();
    };
    unread(&mut notifier);
    assert!(begun(&notifier).is_empty());
    notifier.update(|_, cx| cx.notify());
    notifier.run_until_parked();
    assert_eq!(followed(&notifier).len(), 1);
    world.refuse_heads.set(false);
    world.rooms.borrow_mut()[0].channel.name = "Everyone".into();
    world.moved(&mut notifier);
    unread(&mut notifier);
    assert_eq!(begun(&notifier), [(key("general"), 7), (key("random"), 4)]);
}

#[test]
fn positions_an_earlier_build_kept_go_to_the_host_before_a_room_begins() {
    let world = a_world_of_two_rooms();
    let old = BTreeMap::from([("general".to_owned(), 1u64)]);
    let old = view::methods::encode(&old);
    let mut notifier = world.notifier();
    notifier.host().never::<StoreGet>();
    world.start(&mut notifier);
    assert!(followed(&notifier).is_empty(), "the old positions are out");
    notifier
        .host()
        .handle::<StoreGet>(move |key| Ok((key == "reads/0102").then(|| old.clone())));
    notifier.host().answer_held::<StoreGet>();
    notifier.run_until_parked();
    let shown = notifier.host().requests::<methods::TellShown>();
    assert_eq!(shown.len(), 1);
    assert_eq!(
        (shown[0].conversation.clone(), shown[0].since),
        (key("general"), 1)
    );
    assert_eq!(followed(&notifier).len(), 1);
    let seen = notifier.host().requests::<methods::NotifySeenAll>();
    assert_eq!(seen.len(), 1, "the old notifier's rows are read with them");
    let kept = notifier.host().requests::<StoreSet>();
    let removed = |(key, value): &(String, Option<Vec<u8>>)| key == "reads/0102" && value.is_none();
    assert_eq!(kept.iter().filter(|set| removed(set)).count(), 1);
}

#[test]
fn old_positions_that_do_not_read_stay_kept_and_the_rooms_begin() {
    let world = a_world_of_two_rooms();
    let mut notifier = world.notifier();
    notifier
        .host()
        .handle::<StoreGet>(|key| match key.as_str() {
            "reads/0102" => Err(view::host::malformed("the store is unavailable".into())),
            _ => Ok(None),
        });
    world.start(&mut notifier);
    let kept = notifier.host().requests::<StoreSet>();
    assert!(
        kept.iter().all(|(key, _)| !key.starts_with("read")),
        "{kept:?}"
    );
    assert!(notifier.host().requests::<methods::TellShown>().is_empty());
    assert_eq!(followed(&notifier).len(), 1);
}

#[test]
fn a_disconnected_session_cannot_carry_reads_into_the_next_one() {
    let world = a_world_of_two_rooms();
    let old = BTreeMap::from([("general".to_owned(), 1u64)]);
    let old = view::methods::encode(&old);
    let mut notifier = world.notifier();
    notifier.host().never::<StoreGet>();
    world.start(&mut notifier);
    let session = notifier.host().stream::<HostSession>();
    session.send(Session::default());
    notifier.run_until_parked();
    notifier
        .host()
        .handle::<StoreGet>(move |key| Ok((key == "reads/0102").then(|| old.clone())));
    notifier.host().answer_held::<StoreGet>();
    notifier.run_until_parked();
    let told = notifier.host().requests::<methods::TellShown>();
    assert!(told.is_empty(), "{told:?}");
    assert!(begun(&notifier).is_empty());
    let kept = notifier.host().requests::<StoreSet>();
    assert!(kept.iter().all(|(key, _)| key != "reads/0102"), "{kept:?}");
}
