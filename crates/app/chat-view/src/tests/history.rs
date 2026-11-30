//! A room's history as it grows: it opens at its newest on a page, a block reads again only the
//! rows it wrote, its first row in view reads the page before, and a room left keeps one page and
//! where it stood; a list follows its end only where the reader is (and on their own post).
use super::*;
use crate::composer::Place;
use std::cell::Cell;
use std::rc::Rc;
use view::{ListOffset, px};

fn history(head: Rc<Cell<u64>>) -> (TestAppContext, Entity<Chat>) {
    paged(head, 1)
}

fn paged(head: Rc<Cell<u64>>, replies: u64) -> (TestAppContext, Entity<Chat>) {
    paged_with(head, replies, marked_row)
}

fn paged_with(
    head: Rc<Cell<u64>>,
    replies: u64,
    rows: fn(u64) -> MsgRow,
) -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    answer_both(
        &cx.host(),
        rooms_alone(move |query| {
            Ok(match query {
                Asked::Chat(Query::Channels { .. }) => Answer::Rooms(page(vec![
                    channel("general", "General", head.get()),
                    channel("random", "Random", 0),
                ])),
                Asked::Talk(conversations::Query::Roots {
                    at:
                        conversations::Address {
                            resource: conversations::Resource { id: channel_id, .. },
                            ..
                        },
                    page: asked,
                    ..
                }) if channel_id == "general" => {
                    let below = asked
                        .after
                        .as_deref()
                        .map(|after| u64::MAX - cursor_seq(after));
                    let top = below.map_or(head.get(), |below| below - 1);
                    let limit = asked.limit().min(top);
                    let oldest = top + 1 - limit;
                    let general = room_key("general");
                    Answer::Talk(conversations::Reply::Roots(::chat::PageResponse {
                        height: 1,
                        items: (oldest..=top).rev().map(rows).collect(),
                        next: (limit < top).then(|| conversations::roots_below(&general, oldest)),
                    }))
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
                }) if channel_id == "general" => {
                    let half = asked.limit() / 2;
                    let lo = seq.saturating_sub(half).max(1);
                    let hi = seq.saturating_add(half).min(head.get());
                    Answer::Talk(conversations::Reply::Messages(
                        (lo..=hi).map(rows).collect(),
                    ))
                }
                Asked::Talk(conversations::Query::Thread {
                    root_seq,
                    page: asked,
                    ..
                }) => {
                    let from = asked.after.as_deref().map_or(0, cursor_seq);
                    let under = (1..=replies).map(|reply| 10_000 + root_seq * 100 + reply);
                    let mut since = under.filter(|seq| *seq > from);
                    let items: Vec<MsgRow> = since
                        .by_ref()
                        .take(asked.limit() as usize)
                        .map(|seq| MsgRow {
                            thread: Some(root_seq),
                            ..row(seq, 8, "a reply")
                        })
                        .collect();
                    let last = items.last().map_or(from, |reply| reply.seq);
                    let more = since.next().is_some();
                    let general = room_key("general");
                    Answer::Talk(conversations::Reply::Thread {
                        root: Some(rows(root_seq)),
                        replies: ::chat::PageResponse {
                            height: 1,
                            items,
                            next: more
                                .then(|| conversations::replies_after(&general, root_seq, last)),
                        },
                    })
                }
                Asked::Talk(conversations::Query::Reactors { .. }) => {
                    Answer::Talk(conversations::Reply::Reactors(Vec::new()))
                }
                query => chat_reply(query),
            })
        }),
    );
    let view = cx.open::<Chat>();
    cx.run_until_parked();
    seat(&mut cx);
    let pane = Place {
        x: 0.,
        y: 0.,
        width: 400.,
        height: 260.,
    };
    cx.update(&view, |chat, _, cx| {
        chat.layout.placed(pane);
        cx.notify();
    });
    (cx, view)
}

fn asked(cx: &TestAppContext) -> Vec<conversations::Query> {
    cx.host().requests::<Ask<::conversations::Conversations>>()
}

fn open(cx: &mut TestAppContext, key: &str) {
    cx.simulate_click(key);
    cx.run_until_parked();
}

fn held(view: &Entity<Chat>) -> (usize, u64, u64) {
    view.read(|chat| {
        let rows = chat.room.as_ref().unwrap().messages.ready().unwrap();
        let (first, last) = (rows.first().unwrap().seq, rows.last().unwrap().seq);
        (rows.len(), first, last)
    })
}

#[test]
fn a_room_opens_on_one_screenful_of_its_newest_roots() {
    let (mut cx, view) = history(Rc::new(Cell::new(600)));
    let before = asked(&cx).len();
    open(&mut cx, "chat-sidebar-channel-general");
    let limits: Vec<_> = asked(&cx)[before..]
        .iter()
        .filter_map(|query| match query {
            conversations::Query::Roots { page, .. } => Some(page.limit),
            _ => None,
        })
        .collect();
    assert_eq!(limits, [Some(11)], "one page, a screenful");
    assert_eq!(held(&view), (11, 590, 600));
    view.read(|chat| assert!(chat.room.as_ref().unwrap().has_older));
}

#[test]
fn before_any_pane_is_placed_a_room_reads_a_screenful_of_the_window() {
    let (mut cx, view) = history(Rc::new(Cell::new(600)));
    cx.simulate_resize(766., 640.);
    cx.update(&view, |chat, _, cx| {
        chat.layout.pane = None;
        chat.layout.tallest = 0.;
        cx.notify();
    });
    let before = asked(&cx).len();
    open(&mut cx, "chat-sidebar-channel-general");
    let limits: Vec<_> = asked(&cx)[before..]
        .iter()
        .filter_map(|query| match query {
            conversations::Query::Roots { page, .. } => Some(page.limit),
            _ => None,
        })
        .collect();
    assert_eq!(limits, [Some(screenful(640.))], "the window's height");
}

#[test]
fn a_block_reads_again_only_the_rows_it_wrote_and_a_new_root_one_page() {
    let head = Rc::new(Cell::new(600));
    let (mut cx, view) = history(head.clone());
    let changes_talk = cx
        .host()
        .stream::<Changes<::conversations::Conversations>>();
    open(&mut cx, "chat-sidebar-channel-general");
    let before = asked(&cx).len();
    let chose = (
        ::chat::room("general").key(),
        595u64,
        "👍".to_owned(),
        Principal::Account(9),
    );
    changes_talk.send(block(4, vec![conversations::tables::REACTIONS.key(&chose)]));
    cx.run_until_parked();
    let since = &asked(&cx)[before..];
    let roots = |query: &conversations::Query| matches!(query, conversations::Query::Roots { .. });
    assert!(!since.iter().any(roots), "no page of roots: {since:?}");
    let around = |query: &conversations::Query| matches!(query, conversations::Query::MessagesAroundAt { seq: 595, page, .. } if page.limit == Some(1));
    assert!(
        since.iter().any(around),
        "the row it wrote, alone: {since:?}"
    );
    let reactors = |query: &conversations::Query| matches!(query, conversations::Query::Reactors { seqs, .. } if seqs == &[595]);
    assert!(
        since.iter().any(reactors),
        "who chose on it alone: {since:?}"
    );
    head.set(601);
    let before = asked(&cx).len();
    changes_talk.send(block(5, posted("general")));
    cx.run_until_parked();
    let pages = asked(&cx)[before..]
        .iter()
        .filter(|query| roots(query))
        .count();
    assert_eq!(pages, 1);
    assert_eq!(held(&view), (12, 590, 601), "the older rows stay");
}

#[test]
fn a_room_opened_again_shows_at_once_and_reads_only_what_was_written_since() {
    let (mut cx, view) = history(Rc::new(Cell::new(600)));
    let changes_talk = cx
        .host()
        .stream::<Changes<::conversations::Conversations>>();
    home(&mut cx, &view);
    open(&mut cx, "chat-sidebar-channel-general");
    home(&mut cx, &view);
    open(&mut cx, "chat-sidebar-channel-random");
    let edited = (::chat::room("general").key(), 597u64);
    changes_talk.send(block(4, vec![conversations::tables::MESSAGES.key(&edited)]));
    cx.run_until_parked();
    let before = asked(&cx).len();
    home(&mut cx, &view);
    open(&mut cx, "chat-sidebar-channel-general");
    assert_eq!(held(&view), (11, 590, 600), "the rows it showed");
    let since = &asked(&cx)[before..];
    let whole = |query: &conversations::Query| matches!(query, conversations::Query::Roots { .. });
    assert!(
        !since.iter().any(whole),
        "nothing read again whole: {since:?}"
    );
    let around = |query: &conversations::Query| {
        matches!(
            query,
            conversations::Query::MessagesAroundAt { seq: 597, .. }
        )
    };
    assert!(since.iter().any(around), "the row written since: {since:?}");
}

#[test]
fn a_thread_opened_again_shows_its_replies_at_once_and_reads_them_behind() {
    let (mut cx, view) = history(Rc::new(Cell::new(600)));
    open(&mut cx, "chat-sidebar-channel-general");
    cx.update(&view, |chat, _, cx| {
        chat.open_thread(595, cx);
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(&view, |chat, _, cx| {
        chat.close_thread(595);
        cx.notify();
    });
    let before = asked(&cx).len();
    cx.update(&view, |chat, _, cx| {
        chat.open_thread(595, cx);
        cx.notify();
    });
    view.read(|chat| {
        let thread = chat.room.as_ref().unwrap().threads.get(&595).unwrap();
        let shown = thread.replies.ready().map(|replies| replies.len());
        assert_eq!(shown, Some(1), "shown before any read lands");
    });
    cx.run_until_parked();
    let thread =
        |query: &&conversations::Query| matches!(query, conversations::Query::Thread { .. });
    let reads = asked(&cx)[before..].iter().filter(thread).count();
    assert_eq!(reads, 1, "read again behind");
}

fn a_page_out_when_the_room_is_left(earlier: bool) -> (usize, bool) {
    let (mut cx, view) = paged(Rc::new(Cell::new(600)), 5);
    open(&mut cx, "chat-sidebar-channel-general");
    cx.update(&view, |chat, _, cx| {
        chat.open_thread(595, cx);
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(&view, |chat, _, cx| {
        let thread = chat.room.as_mut().unwrap().threads.get_mut(&595).unwrap();
        match earlier {
            true => {
                thread.earlier = true;
                chat.reached_first(Pane::Thread(595), cx);
            }
            false => {
                thread.has_more = true;
                thread.next = Some(conversations::replies_after(
                    &room_key("general"),
                    595,
                    10_000 + 595 * 100 + 2,
                ));
                chat.load_more_replies(595, cx);
            }
        }
        chat.choose("random".into(), cx);
        chat.room.as_mut().unwrap().threads.insert(
            595,
            crate::Thread {
                root: 595,
                replies: Loadable::Ready(Default::default()),
                earlier: true,
                ..Default::default()
            },
        );
        cx.notify();
    });
    cx.run_until_parked();
    view.read(|chat| {
        let room = chat.room.as_ref().unwrap();
        assert_eq!(room.id, "random");
        let thread = room.threads.get(&595).unwrap();
        (
            thread.replies.ready().map_or(0, |replies| replies.len()),
            thread.earlier,
        )
    })
}

#[test]
fn earlier_replies_out_when_the_room_is_left_land_in_no_other_rooms_thread() {
    assert_eq!(a_page_out_when_the_room_is_left(true), (0, true));
}

#[test]
fn more_replies_out_when_the_room_is_left_land_in_no_other_rooms_thread() {
    assert_eq!(a_page_out_when_the_room_is_left(false), (0, true));
}

fn refusing_rows(cx: &mut TestAppContext) -> Rc<Cell<bool>> {
    let refusing = Rc::new(Cell::new(true));
    let refuses = refusing.clone();
    answer_both(
        &cx.host(),
        rooms_alone(move |query| match query {
            Asked::Talk(conversations::Query::MessagesAroundAt { .. }) if refuses.get() => {
                Err(view::host::Error::new("node_failed", "the node went away"))
            }
            query => Ok(chat_reply(query)),
        }),
    );
    refusing
}

fn asked_row(cx: &TestAppContext, seq: u64) -> usize {
    let asks = cx.host().requests::<Ask<::conversations::Conversations>>();
    let covers = |query: &&conversations::Query| match query {
        conversations::Query::MessagesAroundAt {
            at:
                conversations::Address {
                    resource: conversations::Resource { id: channel_id, .. },
                    ..
                },
            seq: at,
            page,
            ..
        } if channel_id == "general" => (*at..*at + page.limit.unwrap_or(1)).contains(&seq),
        _ => false,
    };
    asks.iter().filter(covers).count()
}

fn a_refused_catch_up_read(cx: &mut TestAppContext) -> (Rc<Cell<bool>>, usize) {
    let changes_talk = cx
        .host()
        .stream::<Changes<::conversations::Conversations>>();
    let refusing = refusing_rows(cx);
    let edited = conversations::tables::MESSAGES.key(&(::chat::room("general").key(), 2u64));
    changes_talk.send(block(4, vec![edited]));
    cx.run_until_parked();
    let refused = asked_row(cx, 2);
    assert!(refused > 0, "the row the block wrote was asked");
    (refusing, refused)
}

#[test]
fn a_refused_catch_up_read_is_read_again_by_the_next_block_that_writes_the_room() {
    let (mut cx, _view) = opened();
    let (refusing, refused) = a_refused_catch_up_read(&mut cx);
    refusing.set(false);
    let changes_talk = cx
        .host()
        .stream::<Changes<::conversations::Conversations>>();
    let elsewhere = conversations::tables::MESSAGES.key(&(::chat::room("dm-7-8").key(), 1u64));
    changes_talk.send(block(5, vec![elsewhere]));
    cx.run_until_parked();
    assert_eq!(asked_row(&cx, 2), refused, "a block elsewhere asks nothing");
    let here = conversations::tables::MESSAGES.key(&(::chat::room("general").key(), 1u64));
    changes_talk.send(block(6, vec![here]));
    cx.run_until_parked();
    assert!(
        asked_row(&cx, 2) > refused,
        "asked again by the room's next block"
    );
}

#[test]
fn a_refused_catch_up_read_is_read_again_when_the_room_opens_again() {
    let (mut cx, view) = opened();
    let (refusing, refused) = a_refused_catch_up_read(&mut cx);
    refusing.set(false);
    for room in ["dm-7-8", "general"] {
        cx.update(&view, |chat, _, cx| {
            cx.notify();
            chat.choose(room.into(), cx)
        });
        cx.run_until_parked();
    }
    view.read(|chat| assert_eq!(chat.room.as_ref().unwrap().id, "general"));
    assert!(asked_row(&cx, 2) > refused, "asked again as the room opens");
}

#[test]
fn a_catch_up_read_answered_late_never_lands_over_a_newer_one() {
    let (mut cx, view) = opened();
    let changes = cx
        .host()
        .stream::<Changes<::conversations::Conversations>>();
    let edited = conversations::tables::MESSAGES.key(&(::chat::room("general").key(), 2u64));
    cx.host().never::<Ask<::conversations::Conversations>>();
    changes.send(block(4, vec![edited.clone()]));
    cx.run_until_parked();
    let said = Rc::new(Cell::new("the newer edit"));
    let says = said.clone();
    answer_both(
        &cx.host(),
        rooms_alone(move |query| {
            Ok(match query {
                Asked::Talk(conversations::Query::MessagesAroundAt {
                    at:
                        conversations::Address {
                            resource: conversations::Resource { id: channel_id, .. },
                            ..
                        },
                    ..
                }) if channel_id == "general" => {
                    Answer::Talk(conversations::Reply::Messages(vec![row(2, 8, says.get())]))
                }
                query => chat_reply(query),
            })
        }),
    );
    changes.send(block(5, vec![edited]));
    cx.run_until_parked();
    said.set("the older edit");
    cx.host()
        .answer_held::<Ask<::conversations::Conversations>>();
    cx.run_until_parked();
    let shown = view.read(|chat| {
        let rows = chat.room.as_ref().unwrap().messages.ready().unwrap();
        rows.iter().find(|row| row.seq == 2).unwrap().text.clone()
    });
    assert_eq!(
        shown, "the newer edit",
        "the read answered last was asked first"
    );
}

#[test]
fn a_catch_up_read_of_an_ended_visit_never_lands_over_the_new_visits() {
    let (mut cx, view) = opened();
    let changes_talk = cx
        .host()
        .stream::<Changes<::conversations::Conversations>>();
    let edited = conversations::tables::MESSAGES.key(&(::chat::room("general").key(), 2u64));
    cx.host().never::<Ask<::conversations::Conversations>>();
    changes_talk.send(block(4, vec![edited]));
    cx.run_until_parked();
    let said = Rc::new(Cell::new("the newer edit"));
    let says = said.clone();
    answer_both(
        &cx.host(),
        rooms_alone(move |query| {
            Ok(match query {
                Asked::Talk(conversations::Query::MessagesAroundAt {
                    at:
                        conversations::Address {
                            resource: conversations::Resource { id: channel_id, .. },
                            ..
                        },
                    ..
                }) if channel_id == "general" => {
                    Answer::Talk(conversations::Reply::Messages(vec![row(2, 8, says.get())]))
                }
                query => chat_reply(query),
            })
        }),
    );
    for room in ["dm-7-8", "general"] {
        cx.update(&view, |chat, _, cx| {
            cx.notify();
            chat.choose(room.into(), cx)
        });
        cx.run_until_parked();
    }
    let shown = |view: &Entity<Chat>| {
        view.read(|chat| {
            let rows = chat.room.as_ref().unwrap().messages.ready().unwrap();
            rows.iter().find(|row| row.seq == 2).unwrap().text.clone()
        })
    };
    assert_eq!(
        shown(&view),
        "the newer edit",
        "the new visit read it again"
    );
    said.set("the older edit");
    cx.host()
        .answer_held::<Ask<::conversations::Conversations>>();
    cx.run_until_parked();
    assert_eq!(
        shown(&view),
        "the newer edit",
        "the first visit's read came last"
    );
}

fn list_named<'a>(node: &'a wire::Node, name: &str) -> Option<&'a wire::Node> {
    if let wire::Node::List {
        id: wire::ElementIdWire::Name(id),
        ..
    } = node
        && id == name
    {
        return Some(node);
    }
    node.children()
        .iter()
        .find_map(|child| list_named(child, name))
}

fn follows(cx: &TestAppContext, name: &str) -> bool {
    match list_named(cx.root(), name) {
        Some(wire::Node::List { following_tail, .. }) => *following_tail,
        _ => panic!("no list {name}"),
    }
}

fn state(view: &Entity<Chat>, pane: Pane) -> view::ListState {
    view.read(|chat| chat.drawn(pane).borrow().list.as_ref().unwrap().1.clone())
}

#[test]
fn a_whole_thread_follows_its_end_and_one_with_pages_left_does_not() {
    let (mut cx, view) = history(Rc::new(Cell::new(600)));
    open(&mut cx, "chat-sidebar-channel-general");
    cx.update(&view, |chat, _, cx| {
        chat.open_thread(595, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(follows(&cx, "chat-thread-rows"), "every reply is in");
    let replies = state(&view, Pane::Thread(595));
    let top = replies.logical_scroll_top().item_ix;
    assert_eq!(top, replies.item_count(), "it opens at its last reply");
    cx.update(&view, |chat, _, cx| {
        let room = chat.room.as_mut().unwrap();
        room.threads.get_mut(&595).unwrap().has_more = true;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(
        !follows(&cx, "chat-thread-rows"),
        "its loaded foot is not its end"
    );
}

#[test]
fn an_arrival_moves_nothing_and_the_readers_own_post_goes_to_the_end() {
    let head = Rc::new(Cell::new(600));
    let (mut cx, view) = history(head.clone());
    let changes_talk = cx
        .host()
        .stream::<Changes<::conversations::Conversations>>();
    open(&mut cx, "chat-sidebar-channel-general");
    assert!(follows(&cx, "chat-message-rows"), "a room at its head");
    let rows = state(&view, Pane::Timeline);
    rows.scroll_to(ListOffset {
        item_ix: 0,
        offset_in_item: px(0.),
    });
    head.set(601);
    changes_talk.send(block(5, posted("general")));
    cx.run_until_parked();
    assert_eq!(held(&view).2, 601, "it arrived");
    assert_eq!(rows.logical_scroll_top().item_ix, 0, "and moved nothing");
    cx.host().handle::<HostId>(|kind| Ok(format!("{kind}-1")));
    cx.host().never::<Submit<::chat::Chat>>();
    cx.simulate_focus("draft-general/editor");
    cx.simulate_input("draft-general/editor", "mine");
    cx.simulate_field_key("draft-general/editor", "enter");
    cx.run_until_parked();
    let end = rows.item_count();
    assert_eq!(
        rows.logical_scroll_top().item_ix,
        end,
        "the reader's own: to the end"
    );
}

fn stood(cx: &mut TestAppContext, name: &str, item_ix: usize, offset: f32) {
    let Some(wire::Node::List {
        scroll_handler: Some(handler),
        item_count,
        ..
    }) = list_named(cx.root(), name).cloned()
    else {
        panic!("no list {name} that hears its scroll");
    };
    cx.simulate_event(wire::Event::ListScroll {
        handler,
        event: wire::ListScroll {
            visible_start: item_ix,
            visible_end: item_ix + 5,
            count: item_count,
            is_scrolled: true,
            is_following_tail: false,
            offset: wire::ListOffset {
                item_ix,
                offset_in_item: offset,
            },
        },
    });
}

fn thread_open(cx: &mut TestAppContext, view: &Entity<Chat>, root: u64) {
    cx.update(view, |chat, _, cx| {
        chat.open_thread(root, cx);
        cx.notify();
    });
    cx.run_until_parked();
}

#[test]
fn a_room_and_a_thread_open_at_their_newest() {
    let (mut cx, view) = paged(Rc::new(Cell::new(600)), 40);
    open(&mut cx, "chat-sidebar-channel-general");
    let rows = state(&view, Pane::Timeline);
    assert!(follows(&cx, "chat-message-rows"));
    assert_eq!(
        rows.logical_scroll_top().item_ix,
        rows.item_count(),
        "at its newest"
    );
    let before = asked(&cx).len();
    thread_open(&mut cx, &view, 595);
    let reads: Vec<_> = asked(&cx)[before..]
        .iter()
        .filter_map(|query| match query {
            conversations::Query::Thread { page, .. } => Some(page.limit),
            _ => None,
        })
        .collect();
    assert_eq!(reads, [Some(u64::MAX)], "every reply in one read");
    let replies = state(&view, Pane::Thread(595));
    assert_eq!(replies.item_count(), 41, "the root and its forty replies");
    assert_eq!(
        replies.logical_scroll_top().item_ix,
        41,
        "at its last reply"
    );
}

fn older_reads(cx: &TestAppContext, since: usize) -> usize {
    let older = |query: &&conversations::Query| matches!(query, conversations::Query::Roots { page, .. } if page.after.is_some());
    asked(cx)[since..].iter().filter(older).count()
}

#[test]
fn the_first_row_in_view_reads_the_page_before_it_once() {
    let (mut cx, view) = history(Rc::new(Cell::new(600)));
    open(&mut cx, "chat-sidebar-channel-general");
    let before = asked(&cx).len();
    reach_first(&mut cx, &view);
    assert_eq!(older_reads(&cx, before), 1);
    assert_eq!(held(&view), (22, 579, 600), "a screenful above the first");
    let Some(wire::Node::List { commands, .. }) = list_named(cx.root(), "chat-message-rows") else {
        panic!("no timeline");
    };
    let above = wire::ListCommand::Splice {
        start: 0,
        end: 0,
        count: 11,
    };
    assert_eq!(commands, &[above], "nothing but the page above moves");
    cx.run_until_parked();
    assert_eq!(older_reads(&cx, before), 1, "once");
}

fn one_voice(seq: u64) -> MsgRow {
    MsgRow {
        time: 1_790_264_527_000 + seq * 1_000,
        ..row(seq, 7, "the same voice, the same day")
    }
}

#[test]
fn a_page_by_the_same_voice_on_the_same_day_changes_no_row_on_screen() {
    let (mut cx, view) = paged_with(Rc::new(Cell::new(600)), 1, one_voice);
    open(&mut cx, "chat-sidebar-channel-general");
    let drawn = |view: &Entity<Chat>| view.read(|chat| chat.messages(Pane::Timeline));
    let before = drawn(&view);
    assert_eq!(held(&view).1, 590);
    assert_eq!(
        before.first().map(|message| message.seq),
        Some(591),
        "the oldest row held says only how the first drawn one opens"
    );
    reach_first(&mut cx, &view);
    assert_eq!(held(&view).1, 579);
    let after = drawn(&view);
    let first = after.iter().find(|message| message.seq == 591);
    assert_eq!(
        first.map(|message| (message.show_author, message.opens_day)),
        Some((before[0].show_author, before[0].opens_day)),
        "the row the reader stood on keeps its header and its day"
    );
    assert_eq!(after.first().map(|message| message.seq), Some(580));
}

#[test]
fn a_list_at_its_end_reads_nothing_older() {
    let (mut cx, _) = history(Rc::new(Cell::new(600)));
    open(&mut cx, "chat-sidebar-channel-general");
    let before = asked(&cx).len();
    let count = match list_named(cx.root(), "chat-message-rows") {
        Some(wire::Node::List { item_count, .. }) => *item_count,
        _ => panic!("no timeline"),
    };
    cx.simulate_range("chat-message-list", count - 5..count);
    assert_eq!(older_reads(&cx, before), 0);
    assert!(
        !cx.has_text("Load older messages"),
        "the list reads older rows itself"
    );
}

#[test]
fn a_first_page_shorter_than_its_pane_fills_it() {
    let (mut cx, view) = history(Rc::new(Cell::new(30)));
    open(&mut cx, "chat-sidebar-channel-general");
    let before = asked(&cx).len();
    let mut reached = 0;
    loop {
        cx.simulate_range("chat-message-list", 0..10);
        let sensor = view.read(|chat| crate::listing::first_row(chat, Pane::Timeline));
        if cx.find(&sensor).is_none() {
            break;
        }
        cx.simulate_bounds(&sensor, (0., 0.), (400., 26.));
        cx.run_until_parked();
        reached += 1;
        assert!(reached <= 2, "two pages before the first hold the room");
    }
    assert_eq!(older_reads(&cx, before), 2);
    assert_eq!(held(&view), (30, 1, 30), "the room whole");
    view.read(|chat| {
        assert!(
            !chat.room.as_ref().unwrap().has_older,
            "nothing before seq 1"
        )
    });
}

fn kept(view: &Entity<Chat>, room: &str) -> (usize, u64, u64) {
    view.read(|chat| {
        let rows = &chat.visited[room].rows;
        (rows.len(), rows[0].seq, rows[rows.len() - 1].seq)
    })
}

#[test]
fn a_room_left_keeps_its_newest_page_however_far_up_it_was_read() {
    let (mut cx, view) = history(Rc::new(Cell::new(600)));
    home(&mut cx, &view);
    open(&mut cx, "chat-sidebar-channel-general");
    reach_first(&mut cx, &view);
    reach_first(&mut cx, &view);
    assert_eq!(held(&view).0, 33, "two pages above the first");
    home(&mut cx, &view);
    open(&mut cx, "chat-sidebar-channel-random");
    assert_eq!(kept(&view, "general"), (11, 590, 600));
    view.read(|chat| assert!(chat.visited["general"].has_older));
}

#[test]
fn rows_streamed_into_a_kept_room_slide_its_page() {
    let head = Rc::new(Cell::new(600));
    let (mut cx, view) = history(head.clone());
    let changes_talk = cx
        .host()
        .stream::<Changes<::conversations::Conversations>>();
    let stream = |cx: &mut TestAppContext, rows: u64| {
        for _ in 0..rows {
            head.set(head.get() + 1);
            changes_talk.send(block(head.get(), posted("general")));
            cx.run_until_parked();
        }
    };
    home(&mut cx, &view);
    open(&mut cx, "chat-sidebar-channel-general");
    home(&mut cx, &view);
    open(&mut cx, "chat-sidebar-channel-random");
    stream(&mut cx, 20);
    assert_eq!(
        kept(&view, "general"),
        (11, 590, 600),
        "nothing read while away"
    );
    let before = asked(&cx).len();
    home(&mut cx, &view);
    open(&mut cx, "chat-sidebar-channel-general");
    let pages = asked(&cx)[before..]
        .iter()
        .filter(|query| matches!(query, conversations::Query::Roots { .. }))
        .count();
    assert_eq!(pages, 1, "one read of what came");
    stream(&mut cx, 30);
    home(&mut cx, &view);
    open(&mut cx, "chat-sidebar-channel-random");
    assert_eq!(
        kept(&view, "general"),
        (11, 640, 650),
        "as many rows, the newest"
    );
}

#[test]
fn a_room_returned_to_opens_its_thread_where_it_stood() {
    let (mut cx, view) = paged(Rc::new(Cell::new(600)), 40);
    home(&mut cx, &view);
    open(&mut cx, "chat-sidebar-channel-general");
    thread_open(&mut cx, &view, 595);
    stood(&mut cx, "chat-message-rows", 3, 12.);
    stood(&mut cx, "chat-thread-rows", 30, 7.);
    home(&mut cx, &view);
    open(&mut cx, "chat-sidebar-channel-random");
    let before = asked(&cx).len();
    home(&mut cx, &view);
    open(&mut cx, "chat-sidebar-channel-general");
    view.read(|chat| {
        let thread = chat.room.as_ref().unwrap().threads.get(&595).unwrap();
        assert_eq!(thread.root, 595);
        assert_eq!(
            thread.replies.ready().map(|replies| replies.len()),
            Some(11),
            "its newest page"
        );
        assert!(thread.earlier);
    });
    let reads = asked(&cx)[before..]
        .iter()
        .filter(|query| {
            matches!(
                query,
                conversations::Query::Roots { .. } | conversations::Query::Thread { .. }
            )
        })
        .count();
    assert_eq!(reads, 0, "drawn from what was kept");
    let at = |pane| {
        let top = state(&view, pane).logical_scroll_top();
        (top.item_ix, f32::from(top.offset_in_item))
    };
    assert_eq!(at(Pane::Timeline), (3, 12.), "the room's row");
    assert_eq!(
        at(Pane::Thread(595)),
        (1, 7.),
        "the reply, under the root, now the kept page's first"
    );
}

#[test]
fn a_room_left_above_its_newest_page_lands_where_the_reader_stood() {
    let (mut cx, view) = history(Rc::new(Cell::new(600)));
    home(&mut cx, &view);
    open(&mut cx, "chat-sidebar-channel-general");
    reach_first(&mut cx, &view);
    stood(&mut cx, "chat-message-rows", 4, 0.);
    home(&mut cx, &view);
    open(&mut cx, "chat-sidebar-channel-random");
    home(&mut cx, &view);
    open(&mut cx, "chat-sidebar-channel-general");
    view.read(|chat| {
        let room = chat.room.as_ref().unwrap();
        assert!(room.landed);
        assert_eq!(room.target, 584);
    });
}

#[test]
fn leaving_a_thread_puts_the_room_back_where_the_reader_stood() {
    for touch in [true, false] {
        let design = if touch { "phone" } else { "desktop" };
        let (mut cx, view) = paged(Rc::new(Cell::new(600)), 40);
        if touch {
            cx.simulate_touch(true);
            cx.run_until_parked();
            open(&mut cx, "chat-rooms-channel-general");
        } else {
            open(&mut cx, "chat-sidebar-channel-general");
        }
        stood(&mut cx, "chat-message-rows", 3, 12.);
        thread_open(&mut cx, &view, 595);
        if touch {
            cx.simulate_back();
            cx.run_until_parked();
        } else {
            open(&mut cx, "chat-thread-close");
        }
        view.read(|chat| {
            assert!(
                chat.room.as_ref().unwrap().threads.is_empty(),
                "{design}: the thread is left"
            )
        });
        let Some(wire::Node::List { commands, .. }) = list_named(cx.root(), "chat-message-rows")
        else {
            panic!("{design}: the room's list is drawn again");
        };
        let stood_at = wire::ListCommand::ScrollTo(wire::ListOffset {
            item_ix: 3,
            offset_in_item: 12.,
        });
        assert!(
            commands.contains(&stood_at),
            "{design}: the room is put back on the row the reader left it at, and was told {commands:?}"
        );
    }
}

fn stored(cx: &TestAppContext) -> Option<view::scroll::Anchor> {
    cx.host().kept(&view::scroll::key("general"))
}

fn kept_place(cx: &TestAppContext, anchor: &view::scroll::Anchor) {
    cx.host().keep(&view::scroll::key("general"), anchor);
}

fn standing(view: &Entity<Chat>) -> (String, f32) {
    view.read(|chat| {
        let drawn = chat.drawn(Pane::Timeline).borrow();
        let (_, list) = drawn.list.as_ref().expect("the timeline is drawn");
        let top = list.logical_scroll_top();
        (
            drawn.keys[top.item_ix].clone(),
            f32::from(top.offset_in_item),
        )
    })
}

fn at_newest(cx: &mut TestAppContext, name: &str) {
    let Some(wire::Node::List {
        scroll_handler: Some(handler),
        item_count,
        ..
    }) = list_named(cx.root(), name).cloned()
    else {
        panic!("no list {name} that hears its scroll");
    };
    cx.simulate_event(wire::Event::ListScroll {
        handler,
        event: wire::ListScroll {
            visible_start: item_count.saturating_sub(5),
            visible_end: item_count,
            count: item_count,
            is_scrolled: false,
            is_following_tail: true,
            offset: wire::ListOffset {
                item_ix: item_count,
                offset_in_item: 0.,
            },
        },
    });
}

#[test]
fn a_room_opens_where_the_reader_stood_on_the_last_run() {
    let (mut cx, _) = history(Rc::new(Cell::new(600)));
    open(&mut cx, "chat-sidebar-channel-general");
    stood(&mut cx, "chat-message-rows", 3, 12.);
    cx.run_until_parked();
    let anchor = stored(&cx).expect("where the room stood is kept");
    let (mut again, view) = history(Rc::new(Cell::new(600)));
    kept_place(&again, &anchor);
    open(&mut again, "chat-sidebar-channel-general");
    view.read(|chat| {
        let room = chat.room.as_ref().unwrap();
        assert!(!room.landed, "its row is on the newest page: no landing");
    });
    assert_eq!(standing(&view), (anchor.id, 12.));
}

#[test]
fn a_room_left_far_up_on_the_last_run_lands_where_the_reader_stood() {
    let (mut cx, view) = history(Rc::new(Cell::new(600)));
    open(&mut cx, "chat-sidebar-channel-general");
    reach_first(&mut cx, &view);
    stood(&mut cx, "chat-message-rows", 4, 5.);
    cx.run_until_parked();
    let anchor = stored(&cx).expect("where the room stood is kept");
    assert_eq!(anchor.seq, 584);
    let (mut again, view) = history(Rc::new(Cell::new(600)));
    kept_place(&again, &anchor);
    open(&mut again, "chat-sidebar-channel-general");
    view.read(|chat| {
        let room = chat.room.as_ref().unwrap();
        assert!(room.landed, "above the newest page: it lands");
        assert_eq!(room.target, 584);
    });
    assert_eq!(standing(&view), (anchor.id, 5.));
}

#[test]
fn a_room_back_at_its_newest_keeps_no_place() {
    let (mut cx, _) = history(Rc::new(Cell::new(600)));
    open(&mut cx, "chat-sidebar-channel-general");
    stood(&mut cx, "chat-message-rows", 3, 12.);
    cx.run_until_parked();
    assert!(stored(&cx).is_some(), "where the room stood is kept");
    at_newest(&mut cx, "chat-message-rows");
    cx.run_until_parked();
    assert_eq!(stored(&cx), None, "at its newest it opens there anyway");
}

#[test]
fn a_swap_opens_the_room_where_the_reader_stood() {
    let (mut cx, _) = history(Rc::new(Cell::new(600)));
    open(&mut cx, "chat-sidebar-channel-general");
    stood(&mut cx, "chat-message-rows", 3, 12.);
    cx.run_until_parked();
    let anchor = stored(&cx).expect("kept as the list settled");
    let bytes = cx.snapshot().unwrap();
    let view = cx.restore::<Chat>(&bytes).unwrap();
    cx.run_until_parked();
    assert_eq!(
        standing(&view),
        (anchor.id, 12.),
        "read from the store: the snapshot keeps no place"
    );
}

#[test]
fn a_swap_landing_where_the_reader_stood_keeps_the_thread_open_beside_it() {
    let (mut cx, view) = paged(Rc::new(Cell::new(600)), 40);
    open(&mut cx, "chat-sidebar-channel-general");
    reach_first(&mut cx, &view);
    stood(&mut cx, "chat-message-rows", 4, 5.);
    cx.run_until_parked();
    let anchor = stored(&cx).expect("where the room stood is kept");
    thread_open(&mut cx, &view, 595);
    let bytes = cx.snapshot().unwrap();
    let view = cx.restore::<Chat>(&bytes).unwrap();
    cx.run_until_parked();
    view.read(|chat| {
        let room = chat.room.as_ref().unwrap();
        assert!(room.landed, "above the newest page: it lands");
        assert_eq!(room.target, anchor.seq);
        let root = room.threads.keys().next().copied();
        assert_eq!(root, Some(595), "the thread stays open beside the room");
    });
}

#[test]
fn a_room_left_open_holds_the_rows_its_list_draws_and_a_page_each_side() {
    let head = Rc::new(Cell::new(600));
    let (mut cx, view) = history(head.clone());
    let changes_talk = cx
        .host()
        .stream::<Changes<::conversations::Conversations>>();
    open(&mut cx, "chat-sidebar-channel-general");
    for _ in 0..80 {
        head.set(head.get() + 1);
        changes_talk.send(block(head.get(), posted("general")));
        cx.run_until_parked();
        cx.simulate_viewport(5);
        cx.run_until_parked();
        let drawn = state(&view, Pane::Timeline).held();
        assert!(
            drawn.start <= 2 * 11,
            "two pages above the drawn rows at most"
        );
    }
    let (count, _, newest) = held(&view);
    assert_eq!(newest, 680, "every arrival is held");
    assert!(count < 91, "fewer than the 91 rows it read");
    view.read(|chat| {
        let room = chat.room.as_ref().unwrap();
        assert!(room.has_older, "what went is read again above");
        let held: std::collections::BTreeSet<u64> = room.held_rows().map(|row| row.seq).collect();
        assert!(room.row_read_at.keys().all(|seq| held.contains(seq)));
        assert!(room.reactors.keys().all(|seq| held.contains(seq)));
        assert!(room.in_channel.iter().all(|seq| held.contains(seq)));
        assert!(room.placement_asked.iter().all(|seq| held.contains(seq)));
    });
}

#[test]
fn the_root_of_a_thread_open_beside_the_room_stays_held() {
    let head = Rc::new(Cell::new(600));
    let (mut cx, view) = paged(head.clone(), 3);
    let changes_talk = cx
        .host()
        .stream::<Changes<::conversations::Conversations>>();
    open(&mut cx, "chat-sidebar-channel-general");
    thread_open(&mut cx, &view, 595);
    for _ in 0..80 {
        head.set(head.get() + 1);
        changes_talk.send(block(head.get(), posted("general")));
        cx.run_until_parked();
        cx.simulate_viewport(5);
        cx.run_until_parked();
    }
    view.read(|chat| {
        let root = chat.shown(Pane::Thread(595)).next().map(|row| row.seq);
        assert_eq!(root, Some(595), "the thread pane still shows its root");
    });
}

#[test]
fn the_rows_a_room_let_go_are_read_again_as_its_reader_goes_up() {
    let head = Rc::new(Cell::new(600));
    let (mut cx, view) = history(head.clone());
    let changes_talk = cx
        .host()
        .stream::<Changes<::conversations::Conversations>>();
    open(&mut cx, "chat-sidebar-channel-general");
    for _ in 0..60 {
        head.set(head.get() + 1);
        changes_talk.send(block(head.get(), posted("general")));
        cx.run_until_parked();
        cx.simulate_viewport(5);
        cx.run_until_parked();
    }
    let (count, first, _) = held(&view);
    assert!(first > 600, "the rows it opened on went");
    let before = asked(&cx).len();
    reach_first(&mut cx, &view);
    assert_eq!(older_reads(&cx, before), 1);
    assert_eq!(held(&view), (count + 11, first - 11, 660));
}

#[test]
fn a_file_no_held_row_carries_is_let_go() {
    let (mut cx, view) = history(Rc::new(Cell::new(600)));
    open(&mut cx, "chat-sidebar-channel-general");
    let gone = ("/home/a/gone.png".to_owned(), [7; 32]);
    cx.update(&view, |chat, _, cx| {
        (chat.shown_files).insert(gone.clone(), crate::attach::Shown::default());
        cx.notify();
    });
    cx.run_until_parked();
    view.read(|chat| assert!(!chat.shown_files.contains_key(&gone)));
}
