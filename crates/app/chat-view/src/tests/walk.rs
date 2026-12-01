//! A reader walks a long room, opened at its newest or landed on a message, with replies between
//! its roots: up through its pages, flung down and up, and left open at its newest as messages
//! arrive. Every first row reached reads the page above, and the room holds two pages above.
use super::*;
use std::cell::Cell;
use std::rc::Rc;

const HEAD: u64 = 3_000;

fn page_rows() -> usize {
    screenful(63. * view::design::height::ROW as f32) as usize
}

fn walked(head: Rc<Cell<u64>>, thread: fn(u64) -> Option<u64>) -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    let shown = move |seq: u64| thread(seq).is_some() && seq % 4 == 2;
    let message = move |seq: u64| MsgRow {
        thread: thread(seq),
        height: seq,
        ..row(seq, 7 + seq % 2, &format!("row {seq}"))
    };
    answer_both(
        &cx.host(),
        rooms_alone(move |query| {
            let head = head.get();
            Ok(match query {
                Asked::Chat(Query::Channels { .. }) => {
                    Answer::Rooms(page(vec![channel("general", "General", head)]))
                }
                Asked::Talk(conversations::Query::MessagesAroundAt { seq, page, .. }) => {
                    let lo = seq.saturating_sub(page.limit() / 2).max(1);
                    let hi = (lo + page.limit() - 1).min(head);
                    Answer::Talk(conversations::Reply::Messages(
                        (lo..=hi).map(message).collect(),
                    ))
                }
                Asked::Talk(conversations::Query::Roots { page: asked, .. }) => {
                    let below = (asked.after.as_deref())
                        .map_or(head + 1, |after| u64::MAX - cursor_seq(after));
                    let items: Vec<MsgRow> = (1..below)
                        .rev()
                        .map(message)
                        .filter(|row| row.thread.is_none() || shown(row.seq))
                        .take(asked.limit() as usize)
                        .collect();
                    let oldest = items.last().map(|row| row.seq);
                    let more =
                        oldest.filter(|oldest| (1..*oldest).any(|seq| thread(seq).is_none()));
                    let general = room_key("general");
                    Answer::Talk(conversations::Reply::Roots(::chat::PageResponse {
                        height: 1,
                        items,
                        next: more.map(|oldest| conversations::roots_below(&general, oldest)),
                    }))
                }
                Asked::Talk(conversations::Query::InTimelineAt { seqs, .. }) => {
                    Answer::Talk(conversations::Reply::InTimeline(
                        (seqs.into_iter()).filter(|seq| shown(*seq)).collect(),
                    ))
                }
                query => chat_reply(query),
            })
        }),
    );
    let row = view::design::height::ROW as f32;
    cx.simulate_resize(view::testing::VIEWPORT.0, 63. * row);
    let view = cx.open::<Chat>();
    seat(&mut cx);
    (cx, view)
}

fn roots_alone(_: u64) -> Option<u64> {
    None
}

fn threes_between(seq: u64) -> Option<u64> {
    (!seq.is_multiple_of(4))
        .then_some(seq - seq % 4)
        .filter(|root| *root > 0)
}

fn keys(view: &Entity<Chat>) -> Vec<String> {
    view.read(|chat| chat.timeline_drawn.borrow().keys.clone())
}

fn held(view: &Entity<Chat>) -> (u64, u64, usize) {
    view.read(|chat| {
        let rows = chat.room.as_ref().unwrap().messages.ready().unwrap();
        (rows[0].seq, rows[rows.len() - 1].seq, rows.len())
    })
}

fn landed(view: &Entity<Chat>) -> bool {
    view.read(|chat| chat.room.as_ref().unwrap().landed)
}

fn list_of(node: &wire::Node) -> Option<&wire::Node> {
    if matches!(node, wire::Node::List { .. }) {
        return Some(node);
    }
    node.children().iter().find_map(list_of)
}

// The host asks for the rows it lacks, then says where the list settled.
fn wheel(cx: &mut TestAppContext, view: &Entity<Chat>, at: usize) {
    let count = keys(view).len();
    cx.simulate_range("chat-message-list", at..(at + 10).min(count));
    cx.run_until_parked();
}

// A drag of the scrollbar: the list settles far from the rows the view sent, before the host
// asks for any.
fn fling(cx: &mut TestAppContext, at: usize) {
    let list = cx.find("chat-message-list").and_then(list_of).cloned();
    let Some(wire::Node::List {
        scroll_handler: Some(handler),
        item_count,
        ..
    }) = list
    else {
        panic!("no timeline that hears its scroll");
    };
    cx.simulate_event(wire::Event::ListScroll {
        handler,
        event: wire::ListScroll {
            visible_start: at,
            visible_end: (at + 10).min(item_count),
            count: item_count,
            is_scrolled: true,
            is_following_tail: false,
            offset: wire::ListOffset {
                item_ix: at,
                offset_in_item: 0.,
            },
        },
    });
    cx.run_until_parked();
}

fn bounded(view: &Entity<Chat>, stood: &str, what: &str) {
    let Some(ix) = keys(view).iter().position(|key| key == stood) else {
        panic!(
            "{what}: the row the reader is on, {stood}, went: {:?}",
            held(view)
        );
    };
    assert!(
        ix <= 2 * page_rows(),
        "{what}: {ix} rows held above the reader's, past two pages: {:?}",
        held(view)
    );
}

fn climb(cx: &mut TestAppContext, view: &Entity<Chat>, what: &str, pages: usize) {
    let mut stood = keys(view).last().cloned().expect("rows");
    let mut reads = 0;
    for step in 0..2_000 {
        let now = keys(view);
        let Some(ix) = now.iter().position(|key| *key == stood) else {
            panic!("{what}: step {step}: the row the reader stood on, {stood}, went");
        };
        let at = ix.saturating_sub(7);
        stood = now[at].clone();
        wheel(cx, view, at);
        bounded(view, &stood, &format!("{what}, up step {step}"));
        let first = view.read(|chat| chat.before_first(crate::Pane::Timeline, 0));
        if at > 0 || !first {
            continue;
        }
        let before = held(view);
        let sensor = view.read(|chat| crate::listing::first_row(chat, crate::Pane::Timeline));
        cx.simulate_bounds(&sensor, (0., 0.), (400., 26.));
        cx.run_until_parked();
        let after = held(view);
        assert!(
            after.0 < before.0,
            "{what}: step {step}: the first row read nothing above it: {before:?} -> {after:?}"
        );
        bounded(view, &stood, &format!("{what}, page {reads} above"));
        reads += 1;
        if reads == pages {
            return;
        }
    }
    panic!("{what}: {reads} of {pages} pages read above");
}

fn descend(cx: &mut TestAppContext, view: &Entity<Chat>, what: &str) {
    for step in 0..200 {
        let now = keys(view);
        let at = now.len().saturating_sub(10);
        wheel(cx, view, at);
        bounded(view, &now[at], &format!("{what}, down step {step}"));
        if !landed(view) && held(view).1 == HEAD {
            return;
        }
    }
    panic!("{what}: never read down to the newest: {:?}", held(view));
}

fn walk(thread: fn(u64) -> Option<u64>, land: Option<u64>, what: &str) {
    let head = Rc::new(Cell::new(HEAD));
    let (mut cx, view) = walked(head.clone(), thread);
    let changes_talk = cx
        .host()
        .stream::<Changes<::conversations::Conversations>>();
    match land {
        Some(seq) => {
            cx.host()
                .stream::<view::methods::HostRoute>()
                .send(format!("general/{seq}"));
            cx.run_until_parked();
            assert!(landed(&view), "{what}: landed");
        }
        None => {
            cx.simulate_click("chat-sidebar-channel-general");
            cx.run_until_parked();
        }
    }
    climb(&mut cx, &view, what, 6);

    let rows = keys(&view);
    let foot = rows.len() - 10;
    fling(&mut cx, foot);
    bounded(&view, &rows[foot], &format!("{what}, flung down"));
    descend(&mut cx, &view, what);
    climb(&mut cx, &view, what, 6);
    let top = keys(&view)[0].clone();
    fling(&mut cx, 0);
    bounded(&view, &top, &format!("{what}, flung up"));

    descend(&mut cx, &view, what);
    for arrival in 0..80 {
        head.set(HEAD + arrival + 1);
        changes_talk.send(block(head.get(), posted("general")));
        cx.run_until_parked();
        cx.simulate_viewport(5);
        cx.run_until_parked();
        let now = keys(&view);
        let stood = view.read(|chat| chat.timeline_drawn.borrow().shown.start);
        bounded(
            &view,
            &now[stood.min(now.len() - 1)],
            &format!("{what}, arrival {arrival}"),
        );
    }
    assert_eq!(held(&view).1, HEAD + 80, "{what}: every arrival is held");
    view.read(|chat| {
        let room = chat.room.as_ref().unwrap();
        assert!(room.has_older, "{what}: what went is read again above");
        assert_eq!(
            room.in_channel.is_empty(),
            thread(6).is_none(),
            "{what}: the replies shown in the channel are held"
        );
        let held: std::collections::BTreeSet<u64> = room.held_rows().map(|row| row.seq).collect();
        assert!(room.row_read_at.keys().all(|seq| held.contains(seq)));
        assert!(room.reactors.keys().all(|seq| held.contains(seq)));
        assert!(room.in_channel.iter().all(|seq| held.contains(seq)));
        assert!(room.placement_asked.iter().all(|seq| held.contains(seq)));
    });
}

#[test]
fn a_reader_walks_a_room_opened_at_its_newest() {
    walk(roots_alone, None, "at its newest");
}

#[test]
fn a_reader_walks_a_room_landed_on_a_message() {
    walk(roots_alone, Some(2_000), "landed");
}

#[test]
fn a_reader_walks_a_threaded_room_opened_at_its_newest() {
    walk(threes_between, None, "threaded, at its newest");
}

#[test]
fn a_reader_walks_a_threaded_room_landed_on_a_message() {
    walk(threes_between, Some(2_000), "threaded, landed");
}
