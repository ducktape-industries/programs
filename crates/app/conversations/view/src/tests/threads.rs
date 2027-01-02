//! Reply in thread is offered only where the place's program takes thread replies, as its
//! switches say: a program that turned threads off (quickchat) offers none. Where it takes them, a
//! message's strip carries Open thread for whoever may write, and for anyone else where there are
//! replies to read.
use super::*;
use crate::composer::Target;
use crate::threads_open::{KEPT_OF_THE_REPLIES, ListFit, Share, box_tallest};
use conversations::Switch;

pub(super) fn a_whole_page(talk: Talk) -> (TestAppContext, Entity<Conversation>) {
    a_whole_page_with(talk, |_| {})
}

pub(super) fn a_whole_page_with(
    talk: Talk,
    prepare: impl FnOnce(&mut TestAppContext),
) -> (TestAppContext, Entity<Conversation>) {
    let (mut cx, view, _) = open_on(talk, prepare);
    let route = conversations::link::path(&Address::of(a_page()), None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    (cx, view)
}

#[test]
fn a_program_with_threads_on_offers_reply_in_thread() {
    let (_cx, view) = a_whole_page(Talk::new());
    view.read(|chat| assert!(chat.offered(Pane::Timeline, 1).thread));
}

#[test]
fn a_program_that_turned_threads_off_offers_no_reply_in_thread() {
    let talk = Talk::new();
    talk.switches.borrow_mut().push((Switch::Threads, false));
    let (cx, view) = a_whole_page(talk);
    view.read(|chat| assert!(!chat.offered(Pane::Timeline, 1).thread));
    assert!(cx.find("chat-menu-reply").is_none());
}

#[test]
fn a_place_whose_next_post_goes_to_an_agent_offers_no_reply_in_thread() {
    let (mut cx, view) = a_whole_page(Talk::new());
    seals_to_an_agent(&mut cx);
    view.read(|chat| assert!(!chat.offered(Pane::Timeline, 1).thread));
}

fn seals_to_an_agent(cx: &mut TestAppContext) {
    super::seals::Embedder::says(super::seals::TO_ADA).answers(cx);
    super::seals::ada_answers_sealed(cx, None);
    let framing = cx.host().stream::<view::methods::FramingGiven>();
    framing.send(super::seals::takes_posts(1, 0));
    cx.run_until_parked();
}

#[test]
fn a_thread_from_before_a_place_seals_to_an_agent_says_why_it_takes_no_reply() {
    for touch in [false, true] {
        let (mut cx, view) = a_whole_page(Talk::new());
        cx.simulate_touch(touch);
        cx.update(&view, |chat, _, cx| {
            chat.toggle_thread(InThread::under(2), cx)
        });
        cx.run_until_parked();
        let (reply, post) = view.read(|chat| {
            let room = chat.room.as_ref().expect("the place is open");
            (
                Target::to(room, Some(2)).key(),
                Target::to(room, None).key(),
            )
        });
        cx.simulate_input(&format!("{reply}/editor"), "See you at noon");
        cx.run_until_parked();
        seals_to_an_agent(&mut cx);
        assert!(cx.field_text(&format!("{reply}/editor")).is_none());
        let why = "A sealed conversation with an agent has no threads. Write your message in the conversation itself.";
        assert!(cx.has_text(why), "{:?}", cx.texts());
        assert!(cx.has_text("See you at noon"), "{:?}", cx.texts());
        assert!(cx.find(&format!("{reply}/copy-written")).is_some());
        assert!(cx.find(&format!("{post}/copy-written")).is_none());
        view.read(|chat| assert!(chat.may_write()));
    }
}

#[test]
fn a_thread_below_its_message_is_as_tall_as_its_replies_until_the_box_with_its_field_is_full() {
    let talk = Talk::new();
    talk.replies.borrow_mut().push(MsgRow {
        thread: Some(2),
        ..row(4, 8, "the one reply")
    });
    let (mut cx, view) = a_whole_page(talk);
    cx.simulate_resize(800., 600.);
    cx.update(&view, |chat, _, cx| {
        chat.toggle_thread(InThread::under(2), cx)
    });
    cx.run_until_parked();
    assert!(cx.has_text("the one reply"), "{:?}", cx.texts());
    let fit = view.read(|chat| chat.list_fit(Pane::Thread(2)));
    assert_eq!(fit, ListFit::Boxed);
    let replies = list_in(cx.node("chat-thread-below-2")).expect("its replies list");
    assert!(
        matches!(
            replies,
            view::wire::Node::List {
                sizing: view::wire::ListSizingBehavior::Infer,
                ..
            }
        ),
        "the replies list is sized by its rows, not given a height"
    );
    let boxed = cx.style("chat-thread-below-2");
    assert_eq!(boxed.max_size.height, Some(box_tallest(px(600.)).into()));
    let list = &cx.styles()[replies.style().expect("the list's style")];
    let replies = cx.style("chat-thread-below-2-replies");
    for (gives_way, keeps) in [(list, px(0.).into()), (replies, KEPT_OF_THE_REPLIES.into())] {
        assert_eq!(gives_way.max_size.height, None);
        assert_eq!(gives_way.min_size.height, Some(keeps));
        assert_eq!(
            gives_way.flex_shrink,
            Some(1.),
            "and scrolls in what is left"
        );
    }
    let field = cx.style("chat-thread-below-2-under");
    assert_eq!(
        field.flex_shrink,
        Some(0.),
        "the reply field keeps its height"
    );
    let bar = view::design::bar_room(false);
    assert_eq!(boxed.padding.right, Some(bar.into()));
    for as_wide_as_the_box in [replies, field] {
        assert_eq!(as_wide_as_the_box.margin.right, Some((-bar).into()));
        assert_eq!(as_wide_as_the_box.size.width, None);
    }
}

#[test]
fn a_root_leads_the_replies_open_below_it() {
    for touch in [false, true] {
        let (mut cx, view) = a_whole_page(Talk::new());
        super::below::framed(&mut cx, touch);
        cx.update(&view, |chat, _, cx| {
            chat.toggle_thread(InThread::under(2), cx)
        });
        cx.run_until_parked();
        let replies = view.read(|chat| chat.list_of(Pane::Thread(2)));
        let opened = cx.interactivity("chat-message-m2-unfolded");
        let led = opened.leads.as_ref();
        assert_eq!(led, Some(&view::wire::ElementIdWire::Name(replies.into())));
    }
}

#[test]
fn a_message_with_replies_still_offers_open_thread_on_its_strip() {
    let talk = Talk::new();
    talk.replies.borrow_mut().push(MsgRow {
        thread: Some(2),
        ..row(4, 8, "the one reply")
    });
    let (mut cx, view) = a_whole_page(talk);
    assert!(cx.find("chat-message-m2-replies").is_some());
    cx.simulate_click("chat-message-m2-thread");
    cx.run_until_parked();
    view.read(|chat| assert!(chat.thread(2).is_some()));
}

#[test]
fn a_reply_is_written_from_the_press_on_while_the_replies_before_it_are_read() {
    let talk = Talk::new();
    talk.replies.borrow_mut().push(MsgRow {
        thread: Some(2),
        ..row(4, 8, "the one reply")
    });
    let answering = talk.clone();
    let posted = talk.clone();
    let (mut cx, _view) = a_whole_page(talk);
    cx.host()
        .handle_or_hold::<Ask<conversations::Conversations>>(move |query| {
            let reads_replies = matches!(
                query,
                conversations::Query::Reread {
                    read: conversations::Rows::Replies { .. },
                    ..
                }
            );
            (!reads_replies).then(|| Ok(answering.answer(query)))
        });
    cx.simulate_click("chat-message-m2-thread");
    cx.run_until_parked();
    assert!(cx.is_reading("Reading replies"));
    let page = Address::of(a_page()).place_key();
    let draft = format!("draft-{page}/2");
    let editor = format!("{draft}/editor");
    let focused = cx.focused().and_then(view::wire::Node::key);
    assert_eq!(focused, Some(editor.as_str()));
    cx.simulate_input(&editor, "I will read it tonight.");
    cx.simulate_click(&format!("{draft}/send"));
    cx.run_until_parked();
    let thread = crate::place::in_thread(&page, Some(2));
    let said = [conversations::Block::paragraph("I will read it tonight.")];
    assert!(posted.posted.borrow().iter().any(|op| matches!(
        op, conversations::Op::Post { at, blocks, .. } if at == &thread && blocks == &said
    )));
}

fn room_with_two_originals() -> (TestAppContext, Entity<Conversation>, Talk, Address) {
    let address = Address::of(::chat::room("dm-7-8"));
    let talk = Talk::new();
    talk.rows.borrow_mut().truncate(2);
    for row in talk.rows.borrow_mut().iter_mut() {
        row.root_key = address.root_key();
    }
    talk.switches.borrow_mut().push((Switch::Threads, false));
    let (mut cx, view, talk) = open_on(talk, |_| {});
    cx.memo_checks(false);
    let route = conversations::link::path(&address, None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    (cx, view, talk, address)
}

#[test]
fn retained_and_redrawn_originals_offer_the_same_first_reply() {
    let (mut cx, view, talk, address) = room_with_two_originals();
    let strips = |cx: &TestAppContext| {
        ["m1", "m2"].map(|id| {
            assert!(cx.find(&format!("chat-message-{id}-thumbs-up")).is_some());
            cx.find(&format!("chat-message-{id}-thread")).is_some()
        })
    };
    assert_eq!(strips(&cx), [false, false]);
    let switch = |cx: &mut TestAppContext, enabled| {
        *talk.switches.borrow_mut() = vec![(Switch::Threads, enabled)];
        moved(cx);
    };
    switch(&mut cx, true);
    talk.saved.borrow_mut().push(2);
    moved(&mut cx);
    assert!(cx.find("chat-message-m2-saved").is_some());
    cx.simulate_hover("chat-message-m1-row", true);
    view.read(|chat| {
        assert!(chat.offered(Pane::Timeline, 1).thread);
        assert!(chat.offered(Pane::Timeline, 2).thread);
    });
    assert_eq!(strips(&cx), [true, true]);
    switch(&mut cx, false);
    assert_eq!(strips(&cx), [false, false]);
    switch(&mut cx, true);
    cx.simulate_click("chat-message-m1-thread");
    cx.run_until_parked();
    assert!(cx.find("chat-thread-no-replies").is_some());
    let draft = format!("draft-{}/1", address.place_key());
    let editor = format!("{draft}/editor");
    let focused = cx.focused().and_then(view::wire::Node::key);
    assert_eq!(focused, Some(editor.as_str()));
    cx.simulate_input(&editor, "first reply");
    cx.simulate_click(&format!("{draft}/send"));
    cx.run_until_parked();
    let target = crate::place::in_thread(&address.place_key(), Some(1));
    assert!(talk.posted.borrow().iter().any(|op| matches!(
        op, conversations::Op::Post { at, blocks, .. }
            if at == &target && blocks == &[conversations::Block::paragraph("first reply")]
    )));
}

#[test]
fn the_first_reply_is_visible_at_once_and_counted_when_posted() {
    let (mut cx, view, talk) = opened();
    super::below::framed(&mut cx, false);
    let route = a_whole_page_thread(2);
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    let line = "chat-message-m2-reply-separator";
    assert!(cx.has_text("hi there"), "{:?}", cx.texts());
    assert_eq!(super::linked::says(&cx, line), ["Thread"]);
    cx.host().never::<Submit<::conversations::Conversations>>();
    let draft = format!("draft-{}/2", Address::of(a_page()).place_key());
    cx.simulate_input(&format!("{draft}/editor"), "first reply");
    cx.simulate_click(&format!("{draft}/send"));
    cx.run_until_parked();
    assert!(cx.has_text("first reply"), "{:?}", cx.texts());
    assert_eq!(super::linked::says(&cx, line), ["Thread"]);
    talk.replies.borrow_mut().push(MsgRow {
        root_key: Address::of(a_page()).root_key(),
        thread: Some(2),
        message_id: waiting_id(&view),
        ..row(4, 7, "first reply")
    });
    moved(&mut cx);
    assert_eq!(super::linked::says(&cx, line), ["1 reply"]);
}

#[test]
fn restored_originals_read_the_current_switch_without_a_new_route() {
    let (mut cx, _, talk, _) = room_with_two_originals();
    let snapshot = cx.snapshot().unwrap();
    talk.switches.borrow_mut().clear();
    let restored = cx.restore::<Conversation>(&snapshot).unwrap();
    cx.run_until_parked();
    restored.read(|chat| assert!(chat.offered(Pane::Timeline, 1).thread));
    assert!(cx.find("chat-message-m1-thread").is_some());
}

#[test]
fn restoring_a_room_keeps_thread_reading_separate_from_writing() {
    let (mut cx, _, talk, address) = room_with_two_originals();
    let snapshot = cx.snapshot().unwrap();
    talk.switches.borrow_mut().clear();
    talk.replies.borrow_mut().push(MsgRow {
        thread: Some(1),
        root_key: address.root_key(),
        ..row(4, 8, "under the first")
    });
    for sealed in [false, true] {
        if sealed {
            *talk.access.borrow_mut() = Some(Access::OPEN);
            talk.sealing.borrow_mut().push(address.resource.clone());
        } else {
            *talk.access.borrow_mut() = Some(Access {
                posting: conversations::Posting::Closed,
                ..Access::OPEN
            });
        }
        let restored = cx.restore::<Conversation>(&snapshot).unwrap();
        cx.run_until_parked();
        assert!(cx.find("chat-message-m2-thread").is_none(), "nothing in it");
        cx.simulate_click("chat-message-m1-thread");
        cx.run_until_parked();
        restored.read(|chat| {
            assert!(chat.thread(1).is_some());
            assert!(!chat.may_write());
        });
        let draft = format!("draft-{}/1/editor", address.place_key());
        assert!(cx.find(&draft).is_none());
    }
}

pub(super) fn stage_pictures(cx: &mut TestAppContext, chat_view: &Entity<Conversation>, key: &str) {
    cx.update(chat_view, |chat, _, cx| {
        let mut draft = chat.drafts.get_mut(key).expect("the composer's draft");
        for file in 0..12 {
            draft.attach(
                view::methods::Picked {
                    file: 100 + file,
                    name: format!("shot-{file}.png"),
                    size: 5,
                },
                None,
            );
        }
        cx.notify();
    });
    cx.run_until_parked();
    let last = chat_view.read(|chat| {
        chat.drafts
            .get(key)
            .unwrap()
            .attachments
            .last()
            .map(|file| file.id)
    });
    let last = format!(
        "{key}/file/{}/picture",
        last.expect("the last picture staged")
    );
    let named = cx.interactivity(&last).aria.label.as_deref();
    assert!(named.is_some_and(|named| named.starts_with("shot-11.png")));
}

pub(super) fn text_and_files_scroll_in(share: Share, cx: &TestAppContext, key: &str) {
    let (_, pane) = cx.viewport();
    let share = share.tallest(px(pane));
    let column = cx.style(&format!("{key}/text"));
    assert_eq!(
        column.max_size.height,
        Some(share.into()),
        "the field and its staged files stand at most its share of the pane"
    );
    assert_eq!(
        format!("{:?}", column.overflow.y),
        "Some(Scroll)",
        "and scroll inside it"
    );
    let children = cx.node(&format!("{key}/text")).children();
    assert_eq!(
        children.len(),
        2,
        "the field and the strip a voice is said into: the files stand over them"
    );
    let files = cx.style(&format!("{key}/files"));
    assert!(files.max_size.height.is_some());
    assert_eq!(
        format!("{:?}", files.overflow.y),
        "Some(Scroll)",
        "the files scroll within their own height however many there are"
    );
    let shrinks = children
        .iter()
        .map(|child| child.style().and_then(|id| cx.styles()[id].flex_shrink));
    assert!(
        shrinks
            .chain([files.flex_shrink])
            .all(|shrinks| shrinks == Some(0.)),
        "each keeps its own height and the column scrolls, so the text never runs under a file"
    );
}

pub(super) fn room_of(chat_view: &Entity<Conversation>) -> String {
    chat_view.read(|chat| (chat.room.as_ref()).map_or(String::new(), |room| room.id.clone()))
}

#[test]
fn a_reply_field_holding_many_pictures_stands_in_its_share_of_the_pane() {
    let (mut cx, view) = a_whole_page(Talk::new());
    cx.simulate_resize(800., 600.);
    cx.update(&view, |chat, _, cx| {
        chat.toggle_thread(InThread::under(2), cx)
    });
    cx.run_until_parked();
    let key = format!("draft-{}/2", room_of(&view));
    stage_pictures(&mut cx, &view, &key);
    text_and_files_scroll_in(Share::OfTheBox { parts: 1 }, &cx, &key);
}

#[test]
fn a_room_field_holding_many_pictures_stands_in_its_share_of_the_pane() {
    let (mut cx, view) = a_whole_page(Talk::new());
    cx.simulate_resize(800., 600.);
    cx.run_until_parked();
    let key = format!("draft-{}", room_of(&view));
    stage_pictures(&mut cx, &view, &key);
    text_and_files_scroll_in(Share::OfThePane, &cx, &key);
}

#[test]
fn a_dragged_pane_caps_the_thread_at_its_new_height_with_nothing_built() {
    let talk = Talk::new();
    talk.replies.borrow_mut().push(MsgRow {
        thread: Some(2),
        ..row(4, 8, "the one reply")
    });
    let (mut cx, view) = a_whole_page(talk);
    cx.simulate_resize(800., 600.);
    cx.update(&view, |chat, _, cx| {
        chat.toggle_thread(InThread::under(2), cx)
    });
    cx.run_until_parked();
    let renders = cx.renders();
    for step in 1..=100 {
        cx.simulate_resize(800. + step as f32, 600. + step as f32);
    }
    assert_eq!(cx.renders(), renders);
    let boxed = cx.style("chat-thread-below-2");
    assert_eq!(boxed.max_size.height, Some(box_tallest(px(700.)).into()));
}

#[test]
fn a_reply_count_arrives_when_it_changes_and_stands_still_when_first_read() {
    let talk = Talk::new();
    let reply = |seq| MsgRow {
        thread: Some(2),
        ..row(seq, 8, "a reply")
    };
    talk.replies.borrow_mut().push(reply(4));
    let (mut cx, _, talk) = open_on(talk, |_| {});
    let route = conversations::link::path(&Address::of(a_page()), None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    let arrives = |cx: &TestAppContext, count: &str| {
        let count = cx.find(count).expect("the count");
        count
            .interactivity()
            .is_some_and(|count| count.motion.is_some())
    };
    assert!(!arrives(&cx, "1 reply"), "read with the page");
    talk.replies.borrow_mut().push(reply(5));
    moved(&mut cx);
    assert!(arrives(&cx, "2 replies"), "it changed while shown");
    let snapshot = cx.snapshot().unwrap();
    list_shows(&mut cx, 0..1);
    list_shows(&mut cx, 0..usize::MAX);
    assert!(!arrives(&cx, "2 replies"), "back on screen, it has arrived");
    let view = cx.restore::<Conversation>(&snapshot).unwrap();
    let kept = view.read(|chat| chat.room.as_ref().unwrap().counted.len());
    assert_eq!(kept, 0, "a snapshot keeps no mark");
}

pub(super) fn list_shows(cx: &mut TestAppContext, visible: std::ops::Range<usize>) {
    list_of_shows(cx, "chat-timeline", visible);
}

pub(super) fn list_of_shows(cx: &mut TestAppContext, pane: &str, visible: std::ops::Range<usize>) {
    list_stands(cx, pane, visible, false);
}

pub(super) fn list_rests_at_its_end(
    cx: &mut TestAppContext,
    pane: &str,
    visible: std::ops::Range<usize>,
) {
    list_stands(cx, pane, visible, true);
}

fn list_stands(
    cx: &mut TestAppContext,
    pane: &str,
    visible: std::ops::Range<usize>,
    is_following_tail: bool,
) {
    use view::wire::{Event, ListRequest, Node};
    let Node::List {
        request_handler,
        item_count,
        ..
    } = *list_in(cx.node(pane)).expect("the pane's list")
    else {
        panic!("{pane} is a list");
    };
    let end = visible.end.min(item_count);
    let request = ListRequest {
        start: visible.start,
        end,
    };
    cx.tick(vec![Event::ListRequest {
        handler: request_handler,
        request,
    }]);
    let top = match is_following_tail {
        true => item_count,
        false => visible.start,
    };
    list_says(cx, pane, visible.start..end, top, is_following_tail);
}

/// As a list that hangs from its foot says it rests there: past its last row, with none in its range.
pub(super) fn list_hangs_at_its_foot(cx: &mut TestAppContext, pane: &str) {
    list_says(cx, pane, usize::MAX..usize::MAX, usize::MAX, true);
}

fn list_says(
    cx: &mut TestAppContext,
    pane: &str,
    visible: std::ops::Range<usize>,
    top: usize,
    is_following_tail: bool,
) {
    use view::wire::{Event, ListOffset, ListScroll, Node};
    let Node::List {
        scroll_handler: Some(scroll_handler),
        item_count,
        ..
    } = *list_in(cx.node(pane)).expect("the pane's list")
    else {
        panic!("{pane} is a list that hears where it stands");
    };
    cx.tick(vec![Event::ListScroll {
        handler: scroll_handler,
        event: ListScroll {
            visible_start: visible.start.min(item_count),
            visible_end: visible.end.min(item_count),
            count: item_count,
            is_scrolled: !is_following_tail,
            is_following_tail,
            offset: ListOffset {
                item_ix: top.min(item_count),
                offset_in_item: 0.,
            },
        },
    }]);
    cx.run_until_parked();
}
