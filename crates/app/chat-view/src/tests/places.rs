//! Another resource's conversation opened at one of its parts through the host route: its
//! timeline is read at that part, follows its tail, keeps a send through a close, and has no roster.
use super::*;
use std::cell::Cell;
use std::rc::Rc;

const PART: &str = "ducktape-industries/pages page 7\u{0}block:5";
const FRAMED: &str = "embed/@ducktape-industries/pages/page/7/block:5/0";
const IN_CHAT: &str = "at/@ducktape-industries/pages/page/7/block:5/0";

fn opened_at_the_part(touch: bool) -> (TestAppContext, Entity<Chat>) {
    opened_by(FRAMED, touch)
}

fn opened_by(route: &str, touch: bool) -> (TestAppContext, Entity<Chat>) {
    let size = match touch {
        true => (390., 844.),
        false => (1280., 800.),
    };
    opened_with(route, touch, size, |cx| threaded(cx, 3, |_| None))
}

fn opened_with(
    route: &str,
    touch: bool,
    (width, height): (f32, f32),
    host: impl FnOnce(&TestAppContext),
) -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    host(&cx);
    let view = cx.open::<Chat>();
    cx.simulate_touch(touch);
    cx.simulate_resize(width, height);
    seat(&mut cx);
    cx.host()
        .stream::<view::methods::HostRoute>()
        .send(route.to_owned());
    cx.run_until_parked();
    (cx, view)
}

fn roots_read_at(cx: &TestAppContext) -> Vec<conversations::Address> {
    cx.host()
        .requests::<Ask<::conversations::Conversations>>()
        .into_iter()
        .filter_map(|query| match query {
            conversations::Query::Roots { at, .. } => Some(at),
            _ => None,
        })
        .collect()
}

#[test]
fn a_part_of_another_resource_opens_its_own_timeline_without_chat_s_room_parts() {
    for touch in [false, true] {
        let (cx, view) = opened_at_the_part(touch);
        let id = view.read(|chat| chat.room.as_ref().map(|room| room.id.clone()));
        assert_eq!(id, Some(crate::place::of_root_key(PART)));
        let part = conversations::Address::of_root_key(PART).unwrap();
        assert!(
            roots_read_at(&cx).contains(&part),
            "the timeline reads at the part: {:?}",
            roots_read_at(&cx)
        );
        let members = cx
            .host()
            .requests::<Ask<::chat::Chat>>()
            .into_iter()
            .filter(|query| matches!(query, Query::Members { .. }))
            .count();
        assert_eq!(members, 0, "a resource place has no chat roster");
        assert!(cx.has_text("row 3"), "{:?}", cx.texts());
        match touch {
            true => {
                assert!(cx.find("chat-room-place").is_some());
                assert!(cx.find("chat-room-page").is_none());
            }
            false => assert!(cx.find("chat-room-header").is_none()),
        }
        assert_eq!(labels_asked(&cx), Vec::new(), "a frame draws no title");
    }
}

fn growing(cx: &TestAppContext, head: Rc<Cell<u64>>) {
    answer_both(
        &cx.host(),
        rooms_alone(move |query| {
            let head = head.get();
            let message = |seq: u64| MsgRow {
                height: seq,
                ..row(seq, 7 + seq % 2, &format!("row {seq}"))
            };
            Ok(match query {
                Asked::Chat(Query::Channels { .. }) => {
                    Answer::Rooms(page(vec![channel("general", "General", 1)]))
                }
                Asked::Talk(conversations::Query::MessagesAroundAt { seq, page, .. }) => {
                    let half = page.limit() / 2;
                    let lo = seq.saturating_sub(half).max(1);
                    let hi = seq.saturating_add(half).min(head);
                    Answer::Talk(conversations::Reply::Messages(
                        (lo..=hi).map(message).collect(),
                    ))
                }
                Asked::Talk(conversations::Query::Roots { .. }) => {
                    Answer::Talk(conversations::Reply::Roots(::chat::PageResponse {
                        height: head,
                        items: (1..=head).map(message).collect(),
                        next: None,
                    }))
                }
                Asked::Chat(Query::Members { .. }) => {
                    Answer::Chat(Reply::Members(page(Vec::new())))
                }
                query => chat_reply(query),
            })
        }),
    );
}

fn opened_growing(head: Rc<Cell<u64>>) -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    growing(&cx, head);
    let view = cx.open::<Chat>();
    cx.simulate_resize(1280., 800.);
    seat(&mut cx);
    cx.host()
        .stream::<view::methods::HostRoute>()
        .send(FRAMED.to_owned());
    cx.run_until_parked();
    (cx, view)
}

fn posted_at_the_part(cx: &mut TestAppContext, height: u64) {
    let keys = vec![
        conversations::tables::ROOTS.key(&(PART.to_owned(), 0u64)),
        conversations::tables::HEADS.key(&"ducktape-industries/pages page 7".to_owned()),
    ];
    cx.host()
        .stream::<Changes<::conversations::Conversations>>()
        .send(block(height, keys));
    cx.run_until_parked();
}

fn list_in(node: &wire::Node) -> Option<&wire::Node> {
    if matches!(node, wire::Node::List { .. }) {
        return Some(node);
    }
    node.children().iter().find_map(list_in)
}

fn scrolled(cx: &mut TestAppContext, tail: bool) {
    let list = list_in(cx.find("chat-message-list").expect("the timeline")).cloned();
    let Some(wire::Node::List {
        scroll_handler: Some(handler),
        item_count,
        ..
    }) = list
    else {
        panic!("the timeline is a list that hears its scroll")
    };
    let end = match tail {
        true => item_count,
        false => item_count.saturating_sub(2),
    };
    cx.simulate_event(wire::Event::ListScroll {
        handler,
        event: wire::ListScroll {
            visible_start: 0,
            visible_end: end,
            count: item_count,
            is_scrolled: !tail,
            is_following_tail: tail,
            offset: wire::ListOffset::default(),
        },
    });
    cx.run_until_parked();
}

fn at_tail(view: &Entity<Chat>) -> bool {
    view.read(|chat| chat.room.as_ref().unwrap().at_tail)
}

fn listed(view: &Entity<Chat>) -> view::ListState {
    view.read(|chat| {
        chat.drawn(Pane::Timeline)
            .borrow()
            .list
            .as_ref()
            .unwrap()
            .1
            .clone()
    })
}

fn timeline(cx: &TestAppContext) -> &wire::Node {
    cx.find("chat-message-list")
        .and_then(list_in)
        .expect("the timeline is a list")
}

fn tail_mode(cx: &TestAppContext) -> bool {
    match timeline(cx) {
        wire::Node::List { following_tail, .. } => *following_tail,
        _ => unreachable!(),
    }
}

fn scrolls_to_end(cx: &TestAppContext) -> bool {
    match timeline(cx) {
        wire::Node::List { commands, .. } => commands
            .iter()
            .any(|command| matches!(command, wire::ListCommand::ScrollToEnd)),
        _ => unreachable!(),
    }
}

#[test]
fn a_part_opens_at_its_end_follows_new_notes_and_lets_the_reader_scroll_up_meanwhile() {
    let head = Rc::new(Cell::new(3));
    let (mut cx, view) = opened_growing(head.clone());
    assert!(at_tail(&view), "it opens at the end");
    assert!(tail_mode(&cx), "its list is drawn in tail mode");
    assert!(cx.has_text("row 3"), "{:?}", cx.texts());
    head.set(4);
    posted_at_the_part(&mut cx, 4);
    assert!(cx.has_text("row 4"), "a new note shows: {:?}", cx.texts());
    assert!(at_tail(&view), "and the panel still follows the end");
    assert!(listed(&view).is_following_tail(), "so does its list");
    scrolled(&mut cx, false);
    assert!(!at_tail(&view), "the reader scrolls up while it follows");
    assert!(
        !listed(&view).is_following_tail(),
        "the list lets go of the tail"
    );
    head.set(5);
    posted_at_the_part(&mut cx, 5);
    assert!(cx.has_text("row 5"), "{:?}", cx.texts());
    assert!(
        !listed(&view).is_following_tail(),
        "a new note doesn't pull a reader who scrolled up"
    );
    assert!(!scrolls_to_end(&cx), "nor scrolls the list to its end");
    assert!(
        tail_mode(&cx),
        "the host keeps tail mode, which follows only at the end"
    );
    scrolled(&mut cx, true);
    assert!(at_tail(&view), "back at the end it follows again");
    assert!(
        listed(&view).is_following_tail(),
        "its list follows the tail again"
    );
}

fn posts_at(cx: &TestAppContext) -> Vec<(conversations::Address, String)> {
    (cx.host()
        .requests::<Submit<::conversations::Conversations>>()
        .into_iter())
    .filter_map(|op| match op {
        conversations::Op::Post { at, blocks, .. } => Some((at, format!("{blocks:?}"))),
        _ => None,
    })
    .collect()
}

#[test]
fn a_note_sent_as_the_panel_closes_goes_out_once_and_leaves_no_error_or_draft() {
    let head = Rc::new(Cell::new(3));
    let (mut cx, view) = opened_growing(head);
    let id = view.read(|chat| chat.room.as_ref().unwrap().id.clone());
    let editor = format!("draft-{id}/editor");
    cx.host().handle::<HostId>(|kind| Ok(format!("{kind}-1")));
    cx.simulate_input(&editor, "closing as it sends");
    cx.simulate_field_key(&editor, "enter");
    cx.host()
        .stream::<view::methods::HostRoute>()
        .send("general".to_owned());
    cx.run_until_parked();
    let part = conversations::Address::of_root_key(PART).unwrap();
    let posts = posts_at(&cx);
    assert_eq!(posts.len(), 1, "one post: {posts:?}");
    assert_eq!(posts[0].0, part, "it posts at the part");
    assert!(posts[0].1.contains("closing as it sends"), "{posts:?}");
    cx.host()
        .stream::<view::methods::HostRoute>()
        .send(FRAMED.to_owned());
    cx.run_until_parked();
    assert_eq!(posts_at(&cx).len(), 1, "reopening sends nothing again");
    let id = view.read(|chat| chat.room.as_ref().unwrap().id.clone());
    let held = cx.field_text(&format!("draft-{id}/editor"));
    assert_eq!(held.as_deref(), Some(""), "the reopened composer is empty");
    assert!(
        !cx.has_text(crate::words::UNSENT),
        "no unsent notice: {:?}",
        cx.texts()
    );
}

#[test]
fn a_part_of_another_resource_is_one_flat_thread_that_offers_no_thread_of_its_own() {
    for touch in [false, true] {
        let (cx, view) = opened_at_the_part(touch);
        assert!(cx.has_text("row 3"), "{:?}", cx.texts());
        let offered = view.read(|chat| chat.offered(crate::Pane::Timeline, 3));
        assert!(!offered.thread, "{offered:?}");
        assert_eq!(view.read(|chat| chat.takes_threads()), Some(false));
        assert!(crate::place::is_part(&crate::place::of_root_key(PART)));
        assert!(!crate::place::is_part("general"));
    }
}

#[test]
fn a_flat_place_names_no_address_and_is_as_tall_as_its_notes_under_its_body() {
    for (touch, high) in [(false, 800.), (true, 844.)] {
        let (mut cx, view) = opened_at_the_part(touch);
        assert!(cx.has_text("Add a comment"), "{:?}", cx.texts());
        let named = (cx.texts().iter()).any(|text| text.contains("ducktape-industries"));
        assert!(!named, "{:?}", cx.texts());
        let root = if touch { "chat" } else { "chat-fit" };
        assert_eq!(
            cx.style(root).size.height,
            None,
            "its height is its content's"
        );
        let rows = cx.find("chat-timeline").and_then(list_in);
        assert!(matches!(
            rows,
            Some(wire::Node::List {
                sizing: wire::ListSizingBehavior::Infer,
                ..
            })
        ));
        cx.simulate_bounds("chat-room-composer", (0., 0.), (390., 96.));
        cx.run_until_parked();
        let cap = view.read(|chat| chat.list_cap(Pane::Timeline));
        assert_eq!(
            cap,
            Some(px(high - 96.)),
            "its notes stop above the composer"
        );
        cx.host()
            .stream::<view::methods::HostRoute>()
            .send("general".to_owned());
        cx.run_until_parked();
        let cap = view.read(|chat| chat.list_cap(Pane::Timeline));
        assert_eq!(cap, None, "a room fills its frame");
    }
}

#[test]
fn the_mention_menu_of_a_short_flat_place_opens_in_the_body_it_was_given() {
    let (mut cx, view) = opened_at_the_part(false);
    let id = view.read(|chat| chat.room.as_ref().unwrap().id.clone());
    cx.simulate_bounds("chat-pane", (0., 0.), (1280., 140.));
    let draft = format!("draft-{id}");
    cx.run_until_parked();
    let room = view.read(|chat| chat.room_place().map(|room| room.height));
    assert_eq!(
        room,
        Some(800.),
        "the room is the body, not the drawn notes"
    );
    let cap = view.read(|chat| chat.embed_cap());
    assert_eq!(cap, 800. / 3., "an embed is capped by the body too");
    cx.simulate_input(&format!("{draft}/editor"), "@");
    assert!(
        cx.find(&format!("{draft}/mentions")).is_some(),
        "the @ menu has room: {:?}",
        cx.texts()
    );
}

#[test]
fn a_flat_place_framed_down_its_window_has_the_whole_body_it_was_given() {
    let (mut cx, view) = opened_at_the_part(false);
    cx.simulate_bounds("chat-pane", (0., 300.), (1280., 140.));
    cx.run_until_parked();
    let room = view.read(|chat| chat.room_place().map(|room| room.height));
    assert_eq!(
        room,
        Some(800.),
        "the body, wherever its frame sits in the window"
    );
    cx.simulate_bounds("chat-room-composer", (0., 344.), (390., 96.));
    cx.run_until_parked();
    let cap = view.read(|chat| chat.list_cap(Pane::Timeline));
    assert_eq!(
        cap,
        Some(px(800. - 96.)),
        "its notes fill the body above the composer"
    );
}

fn labels_asked(cx: &TestAppContext) -> Vec<conversations::Resource> {
    cx.host()
        .requests::<Ask<::conversations::Conversations>>()
        .into_iter()
        .filter_map(|query| match query {
            conversations::Query::Label { resource } => Some(resource),
            _ => None,
        })
        .collect()
}

fn back_to(cx: &TestAppContext, touch: bool) -> Option<String> {
    let key = match touch {
        true => "chat-room-page-back",
        false => "chat-room-back",
    };
    cx.find(key)?;
    let to = cx.interactivity(key).aria.description.as_ref();
    to.map(|to| to.to_string())
}

#[test]
fn a_part_opened_by_its_chat_link_fills_chat_s_pane_under_its_resource_s_title_and_back() {
    for touch in [false, true] {
        let (cx, view) = opened_by(IN_CHAT, touch);
        let page = conversations::Resource::new("ducktape-industries/pages", "page", "7");
        assert_eq!(
            labels_asked(&cx),
            vec![page],
            "its title is asked once, of its resource"
        );
        assert!(cx.has_text("Page 7"), "{:?}", cx.texts());
        assert!(cx.has_text("row 3"), "{:?}", cx.texts());
        match touch {
            true => assert!(cx.find("chat-room-page-back").is_some()),
            false => assert!(cx.find("chat-room-back").is_some()),
        }
        assert_eq!(
            back_to(&cx, touch),
            None,
            "with no trail Back is the arrow alone, to the list"
        );
        assert!(
            !view.read(|chat| chat.fits_content()),
            "it fills chat's pane"
        );
        match touch {
            true => assert!(cx.find("chat-room-page").is_some()),
            false => assert!(cx.find("chat-room-header").is_some()),
        }
    }
}

#[test]
fn back_from_a_room_names_the_part_it_left_by_its_resource_s_title() {
    for touch in [false, true] {
        let (mut cx, view) = opened_by(IN_CHAT, touch);
        cx.host()
            .stream::<view::methods::HostRoute>()
            .send("general/1".to_owned());
        cx.run_until_parked();
        let shown = view.read(|chat| chat.room.as_ref().map(|room| room.id.clone()));
        assert_eq!(shown.as_deref(), Some("general"));
        assert_eq!(back_to(&cx, touch).as_deref(), Some("Page 7"));
    }
}

#[test]
fn copy_link_on_a_part_s_note_copies_the_chat_link_that_opens_the_part() {
    let (_cx, view) = opened_at_the_part(false);
    let (link, chain, id) = view.read(|chat| {
        let chain = chat.session.chain_id.clone();
        (chat.message_link(3), chain, chat.room_id())
    });
    let link = link.expect("a part's note has a link");
    assert!(link.contains("/chat/at/"), "{link}");
    assert_eq!(crate::links::room_route(&chain, &link), Some((id, 3)));
}

fn replied(cx: &TestAppContext) {
    let message = |seq: u64| MsgRow {
        thread: (seq > 1).then_some(1),
        reply_count: if seq == 1 { 2 } else { 0 },
        height: seq,
        ..row(seq, 7 + seq % 2, &format!("row {seq}"))
    };
    answer_both(
        &cx.host(),
        rooms_alone(move |query| {
            Ok(match query {
                Asked::Chat(Query::Channels { .. }) => {
                    Answer::Rooms(page(vec![channel("general", "General", 3)]))
                }
                Asked::Talk(conversations::Query::Roots { .. }) => {
                    Answer::Talk(conversations::Reply::Roots(::chat::PageResponse {
                        height: 1,
                        items: vec![message(1)],
                        next: None,
                    }))
                }
                Asked::Talk(conversations::Query::Thread { .. }) => {
                    Answer::Talk(conversations::Reply::Thread {
                        root: Some(message(1)),
                        replies: ::chat::PageResponse {
                            height: 1,
                            items: vec![message(2), message(3)],
                            next: None,
                        },
                    })
                }
                Asked::Chat(Query::Members { .. }) => {
                    Answer::Chat(Reply::Members(page(Vec::new())))
                }
                query => chat_reply(query),
            })
        }),
    );
}

const THREADISH: [&str; 5] = [
    "repl",
    "Open thread",
    "Huddle",
    "Close thread",
    "In a thread",
];

#[test]
fn a_flat_place_draws_its_replies_under_their_root_and_no_thread_anywhere() {
    for (touch, size) in [(false, (1280., 440.)), (true, (358., 440.))] {
        let (cx, view) = opened_with(FRAMED, touch, size, replied);
        assert!(view.read(|chat| chat.flat()));
        for text in ["row 1", "row 2", "row 3", "Add a comment"] {
            assert!(cx.has_text(text), "{touch} {text}: {:?}", cx.texts());
        }
        assert!(cx.find("chat-messages-loading").is_none(), "{touch}");
        assert!(view.read(|chat| chat.thread_beside().is_none()), "{touch}");
        let threadish =
            (cx.texts().iter()).any(|text| THREADISH.iter().any(|word| text.contains(word)));
        assert!(!threadish, "{touch}: {:?}", cx.texts());
        let offered = view.read(|chat| chat.offered(crate::Pane::Timeline, 1));
        assert!(!offered.thread, "{touch}");
    }
}

fn replying(cx: &TestAppContext, replies: Rc<Cell<u64>>) {
    let message = move |seq: u64, replies: u64| MsgRow {
        thread: (seq > 1).then_some(1),
        reply_count: if seq == 1 { replies } else { 0 },
        height: seq,
        ..row(seq, 7 + seq % 2, &format!("row {seq}"))
    };
    answer_both(
        &cx.host(),
        rooms_alone(move |query| {
            let replies = replies.get();
            Ok(match query {
                Asked::Chat(Query::Channels { .. }) => {
                    Answer::Rooms(page(vec![channel("general", "General", 1)]))
                }
                Asked::Talk(conversations::Query::Roots { .. }) => {
                    Answer::Talk(conversations::Reply::Roots(::chat::PageResponse {
                        height: 1 + replies,
                        items: vec![message(1, replies)],
                        next: None,
                    }))
                }
                Asked::Talk(conversations::Query::MessagesAroundAt { .. }) => {
                    Answer::Talk(conversations::Reply::Messages(vec![message(1, replies)]))
                }
                Asked::Talk(conversations::Query::Thread { .. }) => {
                    Answer::Talk(conversations::Reply::Thread {
                        root: Some(message(1, replies)),
                        replies: ::chat::PageResponse {
                            height: 1 + replies,
                            items: (2..2 + replies).map(|seq| message(seq, 0)).collect(),
                            next: None,
                        },
                    })
                }
                Asked::Chat(Query::Members { .. }) => {
                    Answer::Chat(Reply::Members(page(Vec::new())))
                }
                query => chat_reply(query),
            })
        }),
    );
}

#[test]
fn a_first_reply_landing_while_a_flat_place_is_open_draws_under_its_root() {
    let replies = Rc::new(Cell::new(0));
    let host = replies.clone();
    let (mut cx, view) = opened_with(FRAMED, false, (1280., 440.), |cx| replying(cx, host));
    assert!(cx.has_text("row 1"), "{:?}", cx.texts());
    assert!(!cx.has_text("row 2"));
    replies.set(1);
    posted_at_the_part(&mut cx, 2);
    let texts = cx.texts();
    assert!(cx.has_text("row 2"), "the reply reads flat: {texts:?}");
    let open = view.read(|chat| chat.room.as_ref().map(|room| room.threads.len()));
    assert_eq!(open, Some(1));
    assert!(view.read(|chat| chat.thread_beside().is_none()));
}

fn thread_reads(cx: &TestAppContext) -> usize {
    cx.host()
        .requests::<Ask<::conversations::Conversations>>()
        .into_iter()
        .filter(|query| matches!(query, conversations::Query::Thread { .. }))
        .count()
}

#[test]
fn a_root_with_replies_held_by_any_read_has_them_read_once() {
    let (mut cx, view) = opened_with(FRAMED, false, (1280., 440.), replied);
    let reads = thread_reads;
    assert_eq!(reads(&cx), 1, "the open read its root's replies");
    cx.update(&view, |chat, _, cx| {
        let room = chat.room.as_mut().expect("open");
        let older = MsgRow {
            reply_count: 1,
            height: 1,
            ..row(0, 7, "an older root")
        };
        if let Some(rows) = room.messages.ready_mut() {
            rows.insert(0, older);
        }
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(reads(&cx), 2, "a root an older page brought is read too");
    cx.update(&view, |_, _, cx| cx.notify());
    cx.run_until_parked();
    assert_eq!(reads(&cx), 2, "and each only once");
}

#[test]
fn a_room_still_offers_its_threads_beside_it() {
    let (cx, view) = opened_with("general", false, (1280., 800.), replied);
    assert!(!view.read(|chat| chat.flat()));
    assert!(cx.has_text("2 replies"), "{:?}", cx.texts());
}

struct PagesProgram;
impl program::Program for PagesProgram {
    const NAME: &'static str = "ducktape-industries/pages";
    type Op = ();
    type Query = ();
    type Reply = ();

    fn execute(_: &program::ExecCtx, _: Self::Op) -> Result<(), program::Error> {
        unreachable!()
    }

    fn query(_: &program::QueryCtx, _: Self::Query) -> Result<Self::Reply, program::Error> {
        unreachable!()
    }
}

#[test]
fn a_block_of_the_resource_s_program_shows_its_new_title_in_chat_s_pane() {
    let (mut cx, _view) = opened_by(IN_CHAT, false);
    assert!(cx.has_text("Page 7"), "{:?}", cx.texts());
    let asked = labels_asked(&cx).len();
    cx.host()
        .handle::<Ask<::conversations::Conversations>>(|query| match query {
            conversations::Query::Label { resource } => {
                Ok(conversations::Reply::Label(Some(conversations::Label {
                    title: "Renamed page".into(),
                    path: vec![resource.id],
                })))
            }
            query => panic!("only the title is read again: {query:?}"),
        });
    let change = view::methods::Change {
        height: 9,
        keys: vec![b"page/7".to_vec()],
    };
    (cx.host().stream::<view::methods::Changes<PagesProgram>>()).send(Some(change));
    cx.run_until_parked();
    assert_eq!(
        labels_asked(&cx).len(),
        asked + 1,
        "its title is read again, once"
    );
    assert!(cx.has_text("Renamed page"), "{:?}", cx.texts());
}

#[test]
fn a_block_of_conversations_that_touches_no_hook_reads_no_title_again_in_chat_s_pane() {
    let (mut cx, _view) = opened_by(IN_CHAT, false);
    let asked = labels_asked(&cx).len();
    let change = view::methods::Change {
        height: 9,
        keys: vec![b"unrelated".to_vec()],
    };
    let conversations = cx
        .host()
        .stream::<view::methods::Changes<::conversations::Conversations>>();
    conversations.send(Some(change));
    cx.run_until_parked();
    assert_eq!(labels_asked(&cx).len(), asked);
}
