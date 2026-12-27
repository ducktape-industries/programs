//! The open room's name drops the reader's rooms in a desktop's full-width window alone: by folder, one
//! press from here, the ones last spoken in first, and those with new messages beside the name.
use super::archived::answer;
use super::folders::folder;
use super::korean::read_in;
use super::*;
use crate::rooms_board::LIST;
use hierarchy::{Folder, Hierarchy, Step};
use std::cell::Cell;
use view::methods::{HostNavigate, Navigation, NoticeCount, NoticeCounts, WatchNoticeCounts};

const NAME: &str = "chat-room-name";
const BOARD: &str = "chat-rooms-board";
const EVERY: &str = "chat-rooms-board-every";

fn rooms() -> Vec<ChannelInfo> {
    vec![
        channel("general", "general", 3),
        channel("huddle", "huddle", 1),
        channel("infra", "infra", 4),
        channel("lets-go", "lets-go", 2),
        channel("qa", "qa", 5),
        channel("dm-7-8", "dm", 1),
    ]
}

// tf (1) files infra and lets-go and holds a folder of its own (2), which files huddle. Work (3) stands
// after tf and files qa.
fn workspace(cx: &TestAppContext) {
    let step = |folder: u64, name: &str| Step::Folder {
        folder,
        name: name.to_owned(),
    };
    cx.host().handle::<Ask<Hierarchy>>(move |asked| {
        Ok(match asked {
            hierarchy::Query::Trails { addresses } => {
                let trails = addresses.into_iter().map(|address| {
                    let within = match address.rsplit('/').next() {
                        Some("infra" | "lets-go") => Some(vec![step(1, "tf")]),
                        Some("huddle") => Some(vec![step(1, "tf"), step(2, "calls")]),
                        Some("qa") => Some(vec![step(3, "work")]),
                        _ => None,
                    };
                    (address, within)
                });
                hierarchy::Reply::Trails(trails.collect())
            }
            hierarchy::Query::Folder { folder: 1 } => {
                hierarchy::Reply::Folder(Some(folder(1, "tf", 0)))
            }
            hierarchy::Query::Folder { folder: 2 } => hierarchy::Reply::Folder(Some(Folder {
                parent: Some(1),
                ..folder(2, "calls", 0)
            })),
            hierarchy::Query::Folder { folder: 3 } => {
                hierarchy::Reply::Folder(Some(folder(3, "work", 1)))
            }
            _ => panic!("unexpected hierarchy question"),
        })
    });
}

fn in_general() -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    answer(&cx, rooms());
    workspace(&cx);
    let view = cx.open::<Chat>();
    seat(&mut cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    (cx, view)
}

// What the network answers: the rooms, and when each was last spoken in, which it refuses to say of
// channels while `refuses` is set.
#[derive(Clone, Default)]
struct Answers {
    rooms: Rc<RefCell<Vec<ChannelInfo>>>,
    spoken: Rc<RefCell<BTreeMap<String, u64>>>,
    refuses: Rc<Cell<bool>>,
}

fn names_a_channel(resources: &[conversations::Resource]) -> bool {
    resources.iter().any(|room| !::chat::is_direct(&room.id))
}

fn numbered(rooms: std::ops::Range<u64>) -> impl Iterator<Item = String> {
    rooms.map(|n| format!("c{n:03}"))
}

// Two hundred rooms, general open: c000 was spoken in longest ago and c189 last, and since then the
// direct rooms with 100, 101 and 102.
fn among_two_hundred() -> (TestAppContext, Entity<Chat>, Answers) {
    let direct = |peer: u64| ::chat::dm_channel_id(7, peer);
    let channels = numbered(0..190).map(|id| channel(&id, &id, 1));
    let directs = (100..109).map(|peer| channel(&direct(peer), "dm", 1));
    let general = [channel("general", "general", 1)].into_iter();
    let answers = Answers::default();
    let rooms = general.chain(channels).chain(directs);
    answers.rooms.borrow_mut().extend(rooms);
    let spoken = numbered(0..190).zip(1000..);
    let spoken = spoken.chain((100..103).map(|peer| (direct(peer), 2000 + peer)));
    answers.spoken.borrow_mut().extend(spoken);
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    let told = answers.clone();
    answer_both(&cx.host(), move |query| {
        Ok(match query {
            Asked::Chat(Query::Rooms { .. }) => Answer::Rooms(page(told.rooms.borrow().clone())),
            Asked::Talk(conversations::Query::SpokenAt { resources })
                if told.refuses.get() & names_a_channel(&resources) =>
            {
                return Err(view::host::Error::new("refused", "the node went away"));
            }
            Asked::Talk(conversations::Query::SpokenAt { resources }) => {
                let times = told.spoken.borrow();
                let spoken = resources.into_iter().filter_map(|room| {
                    let time = times.get(&room.id).copied();
                    time.map(|time| (room, time))
                });
                Answer::Talk(conversations::Reply::SpokenAt(spoken.collect()))
            }
            query => chat_reply(query),
        })
    });
    workspace(&cx);
    let view = cx.open::<Chat>();
    seat(&mut cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    cx.simulate_resize(1440., 860.);
    on_desktops(&mut cx, &view, true);
    cx.simulate_bounds("chat-room-header-place", (0., 0.), (1440., 56.));
    (cx, view, answers)
}

fn times_channels_were_asked_of(cx: &TestAppContext) -> usize {
    let asked = cx.host().requests::<Ask<::conversations::Conversations>>();
    let asked = asked.iter().filter(|query| match query {
        conversations::Query::SpokenAt { resources } => names_a_channel(resources),
        _ => false,
    });
    asked.count()
}

fn on_desktops(cx: &mut TestAppContext, view: &Entity<Chat>, on: bool) {
    cx.update(view, |chat, _, cx| {
        chat.full_width.on_desktops = on;
        cx.notify();
    });
    cx.run_until_parked();
}

fn in_general_at_full_width() -> (TestAppContext, Entity<Chat>) {
    let (mut cx, view) = in_general();
    on_desktops(&mut cx, &view, true);
    cx.simulate_bounds("chat-room-header-place", (0., 0.), (1000., 56.));
    (cx, view)
}

fn press(cx: &mut TestAppContext, name: &str) {
    cx.simulate_click(name);
    cx.run_until_parked();
}

fn unread(cx: &mut TestAppContext, rooms: &[&str]) {
    let counts = rooms.iter().map(|room| NoticeCount {
        conversation: format!("@ducktape-industries/chat/room/{room}"),
        unread: 2,
    });
    let counts = NoticeCounts {
        counts: counts.collect(),
    };
    cx.host().stream::<WatchNoticeCounts>().hold(counts);
    cx.run_until_parked();
}

fn room_shown(view: &Entity<Chat>) -> String {
    view.read(|chat| chat.room_id())
}

fn on_the_board(cx: &TestAppContext) -> Vec<String> {
    let rows = keys_in(cx, LIST).into_iter();
    let rows = rows.filter_map(|key| Some(key.strip_prefix("chat-rooms-board-room-")?.to_owned()));
    rows.filter(|room| !room.ends_with("-unread")).collect()
}

#[test]
fn only_a_desktops_full_width_window_drops_rooms_from_the_name() {
    let (mut cx, view) = in_general();
    assert!(cx.find(NAME).is_none(), "off by default");
    assert!(cx.has_text("#general"));
    on_desktops(&mut cx, &view, true);
    assert!(cx.find(NAME).is_some());
    cx.simulate_touch(true);
    cx.run_until_parked();
    assert!(cx.find(NAME).is_none(), "a phone's Back is its list");
    cx.simulate_touch(false);
    cx.run_until_parked();
    on_desktops(&mut cx, &view, false);
    assert!(cx.find(NAME).is_none());
}

#[test]
fn the_name_drops_every_room_by_folder_and_an_outside_press_folds_it() {
    let (mut cx, _view) = in_general_at_full_width();
    assert!(cx.find(BOARD).is_none(), "folded as the window opens");
    assert_eq!(cx.interactivity(NAME).aria.expanded, Some(false));
    press(&mut cx, NAME);
    assert_eq!(cx.interactivity(NAME).aria.expanded, Some(true));
    assert_eq!(
        on_the_board(&cx),
        ["infra", "lets-go", "huddle", "qa", "general", "dm-7-8"]
    );
    assert!(cx.find(EVERY).is_none(), "these are all of them");
    for name in [
        "tf",
        "tf / calls",
        "work",
        "Not in a folder",
        "Direct messages",
    ] {
        assert!(cx.has_text(name), "{name}: {:?}", cx.texts());
    }
    cx.simulate_dismiss("chat-rooms-board-over");
    cx.run_until_parked();
    assert!(cx.find(BOARD).is_none());
    press(&mut cx, NAME);
    cx.simulate_key_down(LIST, "escape");
    cx.run_until_parked();
    assert!(cx.find(BOARD).is_none(), "Escape folds it too");
}

#[test]
fn a_board_that_stands_says_its_own_words_in_the_language_read_now() {
    let (mut cx, _view) = in_general_at_full_width();
    press(&mut cx, NAME);
    let english = cx.texts();
    read_in(&mut cx, "ko-KR");
    for name in ["tf / calls", "폴더 없음", "다이렉트 메시지"] {
        assert!(cx.has_text(name), "{name}: {:?}", cx.texts());
    }
    read_in(&mut cx, "en-GB");
    assert_eq!(cx.texts(), english);
}

#[test]
fn of_two_hundred_rooms_the_board_opens_with_the_two_dozen_last_spoken_in() {
    let (mut cx, _view, _) = among_two_hundred();
    press(&mut cx, NAME);
    let directs = ["dm-7-102", "dm-7-101", "dm-7-100"].map(str::to_owned);
    let first = |channels: Vec<String>| -> Vec<String> {
        let general = ["general".to_owned()].into_iter();
        general.chain(channels).chain(directs.clone()).collect()
    };
    let last_spoken_in = first(numbered(170..190).collect());
    assert_eq!(on_the_board(&cx), last_spoken_in);
    assert!(cx.has_text("All 200 rooms"), "{:?}", cx.texts());
    press(&mut cx, EVERY);
    assert_eq!(on_the_board(&cx).len(), 200);
    assert!(cx.has_text("Fewer rooms"), "{:?}", cx.texts());
    press(&mut cx, EVERY);
    assert_eq!(on_the_board(&cx), last_spoken_in);
    press(&mut cx, EVERY);
    press(&mut cx, NAME);
    press(&mut cx, NAME);
    assert_eq!(on_the_board(&cx), last_spoken_in, "each time it opens");
    unread(&mut cx, &["c003"]);
    let with_a_quiet_one = numbered(3..4).chain(numbered(171..190));
    assert_eq!(
        on_the_board(&cx),
        first(with_a_quiet_one.collect()),
        "one with new messages stands however long nobody spoke in it"
    );
}

#[test]
fn however_many_rooms_the_board_covers_no_more_than_half_of_the_conversation() {
    let (mut cx, _view, _) = among_two_hundred();
    press(&mut cx, NAME);
    let half = Some((860. - 56.) / 2.);
    let tallest = |cx: &TestAppContext| view::testing::drawn_px(cx.style(BOARD).max_size.height);
    assert_eq!(tallest(&cx), half);
    press(&mut cx, EVERY);
    assert_eq!(tallest(&cx), half);
}

#[test]
fn when_channels_were_last_spoken_in_is_read_as_the_board_opens_and_at_no_post() {
    let (mut cx, _view, answers) = among_two_hundred();
    assert_eq!(times_channels_were_asked_of(&cx), 1, "for the first press");
    (answers.spoken.borrow_mut()).insert("c000".to_owned(), 9000);
    cx.host().stand::<::conversations::Conversations>().moved();
    cx.run_until_parked();
    assert_eq!(times_channels_were_asked_of(&cx), 1);
    press(&mut cx, NAME);
    assert_eq!(times_channels_were_asked_of(&cx), 2);
    let stood = on_the_board(&cx);
    assert!(stood.contains(&"c000".to_owned()), "{stood:?}");
    press(&mut cx, NAME);
    assert_eq!(times_channels_were_asked_of(&cx), 2);
}

#[test]
fn a_refused_read_of_when_channels_were_spoken_in_leaves_the_rooms_the_last_one_picked() {
    let (mut cx, _view, answers) = among_two_hundred();
    press(&mut cx, NAME);
    let stood = on_the_board(&cx);
    press(&mut cx, NAME);
    answers.refuses.set(true);
    press(&mut cx, NAME);
    assert_eq!(times_channels_were_asked_of(&cx), 3);
    assert_eq!(on_the_board(&cx), stood);
}

#[test]
fn the_board_stands_while_what_files_its_rooms_is_read_again() {
    let (mut cx, view, answers) = among_two_hundred();
    unread(&mut cx, &["c189"]);
    press(&mut cx, NAME);
    let stood = on_the_board(&cx);
    press(&mut cx, NAME);
    cx.host().never::<Ask<Hierarchy>>();
    (answers.rooms.borrow_mut()).push(channel("came", "came", 1));
    cx.host().stand::<::chat::Chat>().moved();
    cx.run_until_parked();
    view.read(|chat| assert!(!chat.is_filed(), "the read is out"));
    (answers.spoken.borrow_mut()).insert("c000".to_owned(), 9000);
    press(&mut cx, NAME);
    assert_eq!(on_the_board(&cx), stood, "none is laid out before it lands");
    assert!(cx.find(EVERY).is_some());
    assert!(cx.find("chat-room-unread-c189").is_some());
}

#[test]
fn a_board_opened_before_the_first_read_landed_draws_placeholders_and_its_foot() {
    let (mut cx, view) = in_general();
    cx.host().never::<Ask<::conversations::Conversations>>();
    on_desktops(&mut cx, &view, true);
    cx.simulate_bounds("chat-room-header-place", (0., 0.), (1000., 56.));
    press(&mut cx, NAME);
    assert_eq!(on_the_board(&cx), Vec::<String>::new());
    assert!(cx.interactivity("chat-sidebar-loading").aria.busy);
    for stands in [LIST, "chat-rooms-board-inbox", "chat-rooms-board-browse"] {
        assert!(cx.find(stands).is_some(), "{stands}");
    }
}

#[test]
fn a_room_picked_is_one_visit_more_and_so_is_the_inbox() {
    let (mut cx, view) = in_general_at_full_width();
    press(&mut cx, NAME);
    press(&mut cx, "chat-rooms-board-room-infra");
    assert_eq!(room_shown(&view), "infra");
    assert!(cx.find(BOARD).is_none(), "it folds as the room opens");
    let last = |cx: &TestAppContext| cx.host().requests::<HostNavigate>().pop();
    let infra = crate::history::place_of("infra", None, 2);
    assert_eq!(last(&cx), Some(Navigation::Visit(infra)));
    press(&mut cx, NAME);
    press(&mut cx, "chat-rooms-board-inbox");
    view.read(|chat| assert!(chat.inbox_open && chat.room.is_none()));
    assert!(cx.find(BOARD).is_none());
    let inbox = Navigation::Visit(b"inbox".to_vec());
    assert_eq!(last(&cx), Some(inbox), "Back from it shows the room again");
}

#[test]
fn the_arrows_walk_the_rooms_and_go_to_the_column_beside() {
    let (mut cx, view) = in_general_at_full_width();
    press(&mut cx, NAME);
    let at = |view: &Entity<Chat>| {
        view.read(|chat| {
            let board = chat.laid.board().expect("the board is laid out");
            let shelves = board.first.clone().expect("every time landed");
            let at = chat.rooms_board_at(&shelves);
            shelves.rooms().nth(at).map(|room| room.id().to_owned())
        })
    };
    assert_eq!(at(&view).as_deref(), Some("general"), "where the reader is");
    for (key, room) in [
        ("left", "huddle"),
        ("right", "general"),
        ("down", "dm-7-8"),
        ("left", "qa"),
        ("left", "lets-go"),
        ("up", "infra"),
        ("down", "lets-go"),
    ] {
        cx.simulate_key_down(LIST, key);
        cx.run_until_parked();
        assert_eq!(at(&view).as_deref(), Some(room), "{key}");
    }
    assert_eq!(room_shown(&view), "general", "walking opens nothing");
    cx.simulate_key_down(LIST, "enter");
    cx.run_until_parked();
    assert_eq!(room_shown(&view), "lets-go");
}

#[test]
fn rooms_with_new_messages_stand_beside_the_name_and_a_press_goes_there() {
    let (mut cx, view) = in_general_at_full_width();
    unread(&mut cx, &["general", "infra", "dm-7-8"]);
    assert!(cx.find("chat-room-unread-dm-7-8").is_some());
    let infra = cx.interactivity("chat-room-unread-infra");
    assert_eq!(infra.aria.label.as_deref(), Some("#infra, 2 unread"));
    assert!(
        cx.find("chat-room-unread-general").is_none(),
        "the open room is no place to go"
    );
    press(&mut cx, "chat-room-unread-infra");
    assert_eq!(room_shown(&view), "infra");
    assert!(cx.find("chat-room-unread-infra").is_none());
    assert!(cx.find("chat-room-unread-general").is_some());
}

#[test]
fn a_header_with_no_room_for_every_name_counts_the_rest_and_drops_them() {
    let (mut cx, _view) = in_general_at_full_width();
    cx.simulate_resize(640., 800.);
    unread(&mut cx, &["huddle", "infra", "lets-go"]);
    let more = cx.interactivity("chat-room-unread-more");
    assert_eq!(more.aria.label.as_deref(), Some("1 more unread room"));
    assert!(cx.has_text("+1"));
    press(&mut cx, "chat-room-unread-more");
    assert!(cx.find(BOARD).is_some());
}

#[test]
fn over_a_rooms_topics_the_board_is_as_wide_as_the_view_and_one_unread_room_is_named() {
    let (mut cx, _view) = in_general_at_full_width();
    cx.simulate_resize(1388., 900.);
    cx.simulate_bounds("chat-room-header-place", (0., 0.), (360., 56.));
    unread(&mut cx, &["infra", "qa"]);
    assert!(cx.find("chat-room-unread-infra").is_some());
    assert!(cx.has_text("+1"), "{:?}", cx.texts());
    press(&mut cx, NAME);
    let wide = view::testing::drawn_px(cx.style(BOARD).size.width);
    assert_eq!(wide, Some(1388.));
}

#[test]
fn a_room_that_came_while_another_is_open_is_on_the_board() {
    let (mut cx, _view) = in_general_at_full_width();
    let came = channel("release", "release", 0);
    answer(&cx, rooms().into_iter().chain([came]).collect());
    cx.host().stand::<::chat::Chat>().moved();
    cx.run_until_parked();
    press(&mut cx, NAME);
    assert!(on_the_board(&cx).contains(&"release".to_owned()));
}

#[test]
fn a_refused_read_says_why_over_the_rooms_that_stand_and_a_retry_keeps_them() {
    let (mut cx, view) = in_general_at_full_width();
    press(&mut cx, NAME);
    let stood = on_the_board(&cx);
    answer_both(&cx.host(), |query| match query {
        Asked::Chat(Query::Rooms { .. }) => {
            Err(view::host::Error::new("refused", "the index is behind"))
        }
        query => Ok(chat_reply(query)),
    });
    cx.host().stand::<::chat::Chat>().moved();
    cx.run_until_parked();
    assert!(cx.has_text("the index is behind"), "{:?}", cx.texts());
    assert_eq!(on_the_board(&cx), stood);
    press(&mut cx, "chat-rooms-board-retry");
    assert!(cx.has_text("the index is behind"), "refused once more");
    view.read(|chat| assert!(chat.channels.ready().is_some(), "the rooms still stand"));
    answer(&cx, rooms());
    press(&mut cx, "chat-rooms-board-retry");
    assert!(cx.find("chat-rooms-board-refused").is_none());
    assert_eq!(on_the_board(&cx), stood);
}

#[test]
fn the_foot_browses_channels_and_starts_a_channel_or_a_message() {
    for (button, starts) in [
        (
            "browse",
            (|chat| chat.browse.is_some()) as fn(&Chat) -> bool,
        ),
        ("new-channel", |chat| chat.create.is_some()),
        ("new-dm", |chat| chat.dm_pick.is_some()),
    ] {
        let (mut cx, view) = in_general_at_full_width();
        press(&mut cx, NAME);
        press(&mut cx, &format!("chat-rooms-board-{button}"));
        assert!(view.read(starts), "{button}");
        assert!(
            cx.find(BOARD).is_none(),
            "{button}: its dialog stands alone"
        );
        assert_eq!(room_shown(&view), "general");
    }
}

#[test]
fn a_direct_room_is_named_by_whom_it_is_with() {
    let (mut cx, _view) = in_general_at_full_width();
    press(&mut cx, NAME);
    press(&mut cx, "chat-rooms-board-room-dm-7-8");
    let name = cx.interactivity(NAME);
    assert_eq!(name.aria.label.as_deref(), Some("reviewer, your rooms"));
}
