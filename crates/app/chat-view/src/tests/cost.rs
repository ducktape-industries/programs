//! What a tick costs in a full room, per input a reader makes: renders,
//! nodes lowered and changed, patches, bytes and time, printed as a table
//! (`cargo test --release -p chat-view cost -- --ignored --nocapture`).
use super::*;
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

const ROOMS: usize = 30;

fn busy_room(newest: Rc<Cell<u64>>) -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    answer_both(
        &cx.host(),
        rooms_alone(move |query| {
            let top = newest.get();
            Ok(match query {
                Asked::Chat(Query::Channels { .. }) => {
                    let mut rooms = vec![channel("general", "General", top)];
                    let named = |n: usize| channel(&format!("room-{n}"), &format!("Room {n}"), 1);
                    rooms.extend((0..ROOMS).map(named));
                    Answer::Rooms(page(rooms))
                }
                Asked::Talk(conversations::Query::Roots {
                    at:
                        conversations::Address {
                            resource: conversations::Resource { id: channel_id, .. },
                            ..
                        },
                    ..
                }) if channel_id == "general" => {
                    Answer::Talk(conversations::Reply::Roots(::chat::PageResponse {
                        height: 1,
                        items: (top + 1 - ROOM_ROWS as u64..=top).map(marked_row).collect(),
                        next: Some(vec![1]),
                    }))
                }
                query => chat_reply(query),
            })
        }),
    );
    cx.simulate_resize(1200., 800.);
    let view = cx.open::<Chat>();
    seat(&mut cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    cx.simulate_range("chat-message-list", ROOM_ROWS - 20..ROOM_ROWS);
    (cx, view)
}

#[derive(Default)]
struct Cost {
    runs: u32,
    ticks: usize,
    renders: usize,
    nodes: usize,
    lowered: usize,
    changed: usize,
    patches: usize,
    bytes: usize,
    render: Duration,
    lower: Duration,
    diff: Duration,
    encode: Duration,
}

impl Cost {
    fn row(&self, input: &str) -> String {
        let runs = self.runs as usize;
        let each = |time: Duration| format!("{:.0}", time.as_secs_f64() * 1e6 / runs as f64);
        format!(
            "| {input} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
            self.ticks / runs,
            self.renders / runs,
            self.nodes / runs,
            self.lowered / runs,
            self.changed / runs,
            self.patches / runs,
            self.bytes / runs,
            each(self.render),
            each(self.lower),
            each(self.diff),
            each(self.encode),
        )
    }
}

fn changed(before: &wire::Node, after: &wire::Node) -> usize {
    let (mut before, mut after) = (before.clone(), after.clone());
    wire::diff(&mut before, &mut after)
        .iter()
        .map(|patch| match patch {
            wire::Patch::Replace { node, .. } | wire::Patch::Insert { node, .. } => node.count(),
            _ => 1,
        })
        .sum()
}

fn measure(
    cx: &mut TestAppContext,
    runs: u32,
    mut input: impl FnMut(&mut TestAppContext, u32),
) -> Cost {
    let mut cost = Cost {
        runs,
        ..Cost::default()
    };
    for run in 0..runs {
        let before = cx.root().clone();
        input(cx, run);
        for tick in cx.reports() {
            cost.ticks += 1;
            cost.renders += usize::from(tick.rendered);
            cost.lowered += tick.lowered;
            cost.patches += tick.patches;
            cost.bytes += tick.bytes;
            cost.render += tick.render;
            cost.lower += tick.lower;
            cost.diff += tick.diff;
            cost.encode += tick.encode;
        }
        cost.nodes += cx.root().count();
        cost.changed += changed(&before, cx.root());
    }
    cost
}

#[test]
fn a_hover_keeps_every_row_it_did_not_touch() {
    let (mut cx, _) = busy_room(Rc::new(Cell::new(ROOM_ROWS as u64)));
    cx.memo_checks(false);
    cx.simulate_hover("chat-message-m250-row", true);
    cx.simulate_hover("chat-message-m250-row", false);
    let seq = ROOM_ROWS;
    cx.simulate_hover(&format!("chat-message-m{seq}-row"), true);
    let tick = cx.reports()[0];
    assert!(tick.rendered);
    let hovered = format!("chat-message-m{seq}-");
    let timeline = list_in(cx.node("chat-message-list")).expect("the timeline");
    let untouched = timeline
        .children()
        .iter()
        .filter(|row| !row.key().unwrap_or_default().starts_with(&hovered));
    let kept: usize = untouched.map(|row| row.count()).sum();
    let whole = cx.root().count();
    let anew = cx.memos_lowered();
    assert_eq!(anew, [format!("chat-message-m{seq}-drawn")], "lowered anew");
    assert!(
        kept > whole / 2,
        "the rows are most of the tree: {kept} of {whole}"
    );
    assert!(
        tick.lowered < whole / 4,
        "{} lowered, {kept} of {whole} kept",
        tick.lowered
    );
}

fn list_in(node: &wire::Node) -> Option<&wire::Node> {
    match node {
        wire::Node::List { .. } => Some(node),
        node => node.children().iter().find_map(list_in),
    }
}

#[test]
#[ignore = "measurement: prints what each input costs a full room, asserts nothing of it"]
fn a_full_room_measured() {
    const RUNS: u32 = 40;
    let newest = Rc::new(Cell::new(ROOM_ROWS as u64));
    let (mut cx, view) = busy_room(newest.clone());
    cx.memo_checks(false);
    let changes_talk = cx
        .host()
        .stream::<Changes<::conversations::Conversations>>();
    let mut rows = vec![
        "| input | ticks | renders | nodes in tree | nodes lowered | nodes changed | patches | bytes sent | render µs | lower µs | diff µs | encode µs |".to_owned(),
        "|---|---|---|---|---|---|---|---|---|---|---|---|".to_owned(),
    ];
    let top = ROOM_ROWS as u64;
    let cost = measure(&mut cx, RUNS, |cx, run| {
        let seq = top - u64::from(run / 2 % 10);
        cx.simulate_hover(&format!("chat-message-m{seq}-row"), run % 2 == 0);
    });
    rows.push(cost.row("hover a row in / out"));
    let cost = measure(&mut cx, RUNS, |cx, run| {
        let text = "x".repeat(run as usize + 1);
        cx.simulate_input("draft-general/editor", &text);
    });
    rows.push(cost.row("type a letter"));
    let cost = measure(&mut cx, RUNS, |cx, run| {
        let seq = top - u64::from(run % 10);
        cx.update(&view, |chat, _, cx| {
            let rows = chat.room.as_mut().unwrap().messages.ready_mut().unwrap();
            let row = rows.iter_mut().find(|row| row.seq == seq).unwrap();
            row.reactions[0].count += 1;
            cx.notify();
        });
        cx.run_until_parked();
    });
    rows.push(cost.row("a reaction on one row"));
    let cost = measure(&mut cx, RUNS, |cx, run| {
        let end = ROOM_ROWS - (run % 2) as usize;
        cx.simulate_range("chat-message-list", end - 20..end);
    });
    rows.push(cost.row("scroll by one row"));
    let cost = measure(&mut cx, RUNS / 4, |cx, run| {
        let room = match run % 2 {
            0 => "chat-sidebar-channel-room-0",
            _ => "chat-sidebar-channel-general",
        };
        cx.simulate_click(room);
    });
    rows.push(cost.row("open another room"));
    let cost = measure(&mut cx, RUNS / 4, |cx, run| cx.simulate_theme(run % 2 == 0));
    rows.push(cost.row("switch the theme"));
    let mut height = 10;
    let cost = measure(&mut cx, RUNS, |cx, _| {
        height += 1;
        changes_talk.send(block(height, posted("general")));
        cx.run_until_parked();
    });
    rows.push(cost.row("a block that changes nothing"));
    let cost = measure(&mut cx, RUNS, |cx, _| {
        newest.set(newest.get() + 1);
        height += 1;
        changes_talk.send(block(height, posted("general")));
        cx.run_until_parked();
    });
    rows.push(cost.row("a message lands"));
    eprintln!("{}", rows.join("\n"));
    fn regions(node: &wire::Node, depth: usize, out: &mut Vec<String>) {
        if node.count() <= 20 || depth > 8 {
            return;
        }
        if let Some(key) = node.key() {
            out.push(format!("{}{key}: {}", "  ".repeat(depth), node.count()));
        }
        for child in node.children() {
            regions(child, depth + 1, out);
        }
    }
    let mut out = Vec::new();
    regions(cx.root(), 0, &mut out);
    eprintln!("{}", out.join("\n"));
}

fn long_thread(replies: u64) -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    let reply = |seq: u64| {
        let words = "a **bold** word, some `code` and a [link](https://x.example/). ".repeat(8);
        let mut row = parsed_row(seq, 7 + seq % 2, &format!("reply {seq}: {words}"));
        row.thread = (seq > 1).then_some(1);
        row
    };
    answer_both(
        &cx.host(),
        rooms_alone(move |query| {
            Ok(match query {
                Asked::Chat(Query::Channels { .. }) => {
                    Answer::Rooms(page(vec![channel("general", "General", replies + 1)]))
                }
                Asked::Talk(conversations::Query::Roots {
                    at:
                        conversations::Address {
                            resource: conversations::Resource { id: channel_id, .. },
                            ..
                        },
                    ..
                }) if channel_id == "general" => {
                    let mut root = reply(1);
                    root.reply_count = replies;
                    Answer::Talk(conversations::Reply::Roots(page(vec![root])))
                }
                Asked::Talk(conversations::Query::Thread { root_seq, .. }) => {
                    Answer::Talk(conversations::Reply::Thread {
                        root: Some(reply(root_seq)),
                        replies: page((2..=replies + 1).map(reply).collect()),
                    })
                }
                query => chat_reply(query),
            })
        }),
    );
    cx.simulate_resize(1200., 800.);
    let view = cx.open::<Chat>();
    seat(&mut cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    thread(&mut cx, &view, 1);
    (cx, view)
}

#[test]
fn typing_beside_a_long_thread_folds_no_row_again_and_draws_a_screenful() {
    let (mut cx, view) = long_thread(500);
    let drawn = list_in(cx.node("chat-thread-messages"))
        .expect("the thread's list")
        .children()
        .len();
    assert!(drawn < 50, "a screenful of the 501 rows, not {drawn}");
    let folded = view.read(|chat| chat.messages(Pane::Thread(1)));
    cx.simulate_input("draft-general/1/editor", "x");
    let kept = view.read(|chat| Rc::ptr_eq(&folded, &chat.messages(Pane::Thread(1))));
    assert!(kept, "typing folds no row again");
    cx.update(&view, |chat, _, cx| {
        let thread = chat.room.as_mut().and_then(|room| room.threads.get_mut(&1));
        let replies = thread.and_then(|thread| thread.replies.ready_mut());
        replies.expect("the replies")[0].reply_count = 1;
        cx.notify();
    });
    cx.run_until_parked();
    let changed = view.read(|chat| !Rc::ptr_eq(&folded, &chat.messages(Pane::Thread(1))));
    assert!(changed, "a reply reached mutably is folded again");
}

#[test]
#[ignore = "measurement: prints what typing costs beside an open thread, asserts nothing of it"]
fn a_long_thread_measured() {
    const RUNS: u32 = 20;
    let mut rows = vec![
        "| input | ticks | renders | nodes in tree | nodes lowered | nodes changed | patches | bytes sent | render µs | lower µs | diff µs | encode µs |".to_owned(),
        "|---|---|---|---|---|---|---|---|---|---|---|---|".to_owned(),
    ];
    let mut folds = Vec::new();
    for replies in [50, 500, 2000] {
        let (mut cx, view) = long_thread(replies);
        cx.memo_checks(false);
        let shown = view.read(|chat| chat.messages(Pane::Thread(1)).len());
        let cost = measure(&mut cx, RUNS, |cx, run| {
            cx.simulate_input("draft-general/1/editor", &"x".repeat(run as usize + 1));
        });
        rows.push(cost.row(&format!("type in a thread of {replies} ({shown} shown)")));
        let cost = measure(&mut cx, RUNS, |cx, run| {
            cx.simulate_input("draft-general/editor", &"y".repeat(run as usize + 1));
        });
        rows.push(cost.row(&format!("type in the room beside it ({replies})")));
        let (fold, project) = view.read(|chat| {
            let start = Instant::now();
            for _ in 0..RUNS {
                chat.messages(Pane::Thread(1));
            }
            let fold = start.elapsed() / RUNS;
            let start = Instant::now();
            for _ in 0..RUNS {
                chat.burst_projection(Pane::Thread(1));
            }
            (fold, start.elapsed() / RUNS)
        });
        folds.push(format!(
            "thread of {replies}: messages() {} µs, burst_projection() {} µs (both unchanged rows)",
            fold.as_micros(),
            project.as_micros()
        ));
    }
    eprintln!("{}\n{}", rows.join("\n"), folds.join("\n"));
}

fn room_among(rooms: usize) -> TestAppContext {
    room_and_view(rooms).0
}

fn room_and_view(rooms: usize) -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    answer_both(
        &cx.host(),
        rooms_alone(move |query| {
            Ok(match query {
                Asked::Chat(Query::Channels { .. }) => {
                    let mut all = vec![channel("general", "General", ROOM_ROWS as u64)];
                    let named = |n: usize| channel(&format!("room-{n}"), &format!("Room {n}"), 40);
                    all.extend((0..rooms).map(named));
                    Answer::Rooms(page(all))
                }
                Asked::Talk(conversations::Query::Roots {
                    at:
                        conversations::Address {
                            resource: conversations::Resource { id: channel_id, .. },
                            ..
                        },
                    ..
                }) if channel_id == "general" => {
                    Answer::Talk(conversations::Reply::Roots(::chat::PageResponse {
                        height: 1,
                        items: (1..=ROOM_ROWS as u64).map(marked_row).collect(),
                        next: Some(vec![1]),
                    }))
                }
                query => chat_reply(query),
            })
        }),
    );
    cx.simulate_resize(1200., 800.);
    let view = cx.open::<Chat>();
    seat(&mut cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    cx.simulate_range("chat-message-list", ROOM_ROWS - 20..ROOM_ROWS);
    cx.simulate_focus("draft-general/editor");
    cx.run_until_parked();
    (cx, view)
}

// A name typed after `#` narrows the menu and leaves the room list kept.
#[test]
#[ignore = "measurement: prints what a name typed after # costs the view against the rooms listed"]
fn a_name_typed_measured() {
    for rooms in [30, 300, 900] {
        let (mut cx, view) = room_and_view(rooms);
        cx.simulate_input("draft-general/editor", "x");
        let started = Instant::now();
        for _ in 0..20 {
            view.read(|chat| std::hint::black_box(chat.naming_choices('#', "").len()));
        }
        let choices = started.elapsed().as_secs_f64() * 1e6 / 20.;
        let started = Instant::now();
        for _ in 0..20 {
            view.read(|chat| {
                let list = chat.room_list();
                std::hint::black_box(chat.lines(&list.channels).len())
            });
        }
        let listed = started.elapsed().as_secs_f64() * 1e6 / 20.;
        let started = Instant::now();
        for _ in 0..20 {
            view.read(|chat| {
                let all = chat.naming_choices('#', "");
                std::hint::black_box(crate::composer::matching_choices(&all, '#', "r").len())
            });
        }
        let matched = started.elapsed().as_secs_f64() * 1e6 / 20. - choices;
        let typed = [
            "x #",
            "x #r",
            "x #ro",
            "x #roo",
            "x #room",
            "x #room-",
            "x #room-1",
            "x #room-12",
        ];
        let (mut lowered, mut renders, mut whole, mut render, mut lower, mut diff) = (
            0,
            0,
            Duration::ZERO,
            Duration::ZERO,
            Duration::ZERO,
            Duration::ZERO,
        );
        for text in typed {
            cx.simulate_input("draft-general/editor", text);
            for tick in cx.reports() {
                renders += usize::from(tick.rendered);
                lowered += tick.lowered;
                whole += tick.whole;
                render += tick.render;
                lower += tick.lower;
                diff += tick.diff;
            }
        }
        let keys = typed.len() as f64;
        let each = |time: Duration| time.as_secs_f64() * 1e6 / keys;
        eprintln!(
            "{rooms} rooms, {} nodes: # choices {choices:.0} µs, matched {matched:.0} µs, room lines {listed:.0} µs; a # key {:.0} µs (render {:.0} lower {:.0} diff {:.0}), {:.0} nodes lowered, {renders} renders for {keys} keys",
            cx.root().count(),
            each(whole),
            each(render),
            each(lower),
            each(diff),
            lowered as f64 / keys,
        );
    }
}

fn drew(cx: &TestAppContext) -> bool {
    cx.reports().iter().any(|tick| tick.rendered)
}

// A letter the host shows leaves the room undrawn: only what the composer draws of its draft
// (Send, a mention's menu) draws the view again.
#[test]
fn a_letter_that_moves_nothing_drawn_draws_nothing() {
    let mut cx = room_among(30);
    cx.simulate_input("draft-general/editor", "h");
    assert!(drew(&cx), "the first letter turns Send on");
    for text in ["hi", "hi ", "hi t"] {
        cx.simulate_key_down("draft-general/editor", "x");
        assert!(
            !drew(&cx),
            "a key the composer does not claim drew the room"
        );
        cx.simulate_input("draft-general/editor", text);
        assert!(!drew(&cx), "{text:?} drew the room again");
    }
    cx.simulate_input("draft-general/editor", "hi t @");
    assert!(drew(&cx), "a mention's sigil opens its menu");
    cx.simulate_input("draft-general/editor", "");
    assert!(drew(&cx), "the last letter gone turns Send off");
}

#[test]
#[ignore = "measurement: prints what a keystroke costs the view against the rooms it lists"]
fn a_keystroke_measured_whole() {
    const KEYS: u32 = 40;
    for rooms in [30, 300, 900] {
        let mut cx = room_among(rooms);
        let (mut ticks, mut renders, mut whole, mut parts) = (0, 0, Duration::ZERO, Duration::ZERO);
        let mut count = |cx: &TestAppContext| {
            for tick in cx.reports() {
                ticks += 1;
                renders += usize::from(tick.rendered);
                whole += tick.whole;
                parts += tick.render + tick.lower + tick.diff + tick.encode;
            }
        };
        for key in 0..KEYS {
            cx.simulate_key_down("draft-general/editor", "x");
            count(&cx);
            cx.simulate_input("draft-general/editor", &"x".repeat(key as usize + 1));
            count(&cx);
        }
        let each = |time: Duration| time.as_secs_f64() * 1e6 / f64::from(KEYS);
        eprintln!(
            "{rooms} rooms, {} nodes: {:.0} µs a key in the view, {:.0} of it render+lower+diff+encode; {ticks} ticks, {renders} renders for {KEYS} keys",
            cx.root().count(),
            each(whole),
            each(parts),
        );
    }
}
