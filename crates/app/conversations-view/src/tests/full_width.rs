//! Words at their whole width (`Given::full_width`): the reader's own in a box at the right, anyone else's
//! under a small name, what is under way in one line over the field, and off, every message as it stood before.
use super::frame::{hosted_row, rows_answered};
use super::linked::{NOW, Works, ada_the_agent, bound, linking, says, standing, task};
use super::*;
use ::store::standings::{On, Stage};
use agents_trait::mock::{Mark as Working, turned};
use agents_trait::{ActivityState, AskedIn, Now, Stood, Work, Wrote};
use conversations::frame::{Given, Piece, Row, Rows};
use conversations::{Block, Mark, Span};
use view::design::Type;
use view::methods::{
    BlobGet, ChainHeads, Framing, FramingGiven, Head, LinkPlace, LinkVisit, LiveAnnounce, LiveMode,
    LiveTracks, Watching,
};
use view::testing::drawn_px;
use view::wire::Node;
use view::wire::gpui::{AlignItems, FlexDirection, Rgba};

pub(super) const IN_THE_ROOM: &str = "chat-under-way-Timeline";
pub(super) const IN_THE_THREAD: &str = "chat-under-way-Thread(2)";

pub(super) fn page_wide() -> String {
    conversations::link::path(&Address::of(a_page()), None).join("/")
}

pub(super) fn drawn(
    full_width: bool,
    route: String,
    talk: Talk,
    prepare: impl FnOnce(&mut TestAppContext),
) -> (TestAppContext, Entity<Conversation>) {
    let (mut cx, view, _) = open_on(talk, |cx| {
        prepare(cx);
        roster(
            cx,
            vec![person(7, "eddy"), ada_the_agent(), person(9, "bo")],
        );
        cx.host()
            .handle::<BlobGet>(|_| Ok(Some(b"\x89PNG\r\n\x1a\nada".to_vec())));
        cx.host().handle::<LinkVisit>(|_| Ok(()));
    });
    cx.simulate_touch(true);
    cx.simulate_resize(402., 780.);
    cx.host().stream::<ChainHeads>().send(Head {
        time: NOW,
        ..Head::default()
    });
    cx.host().stream::<HostRoute>().send(route);
    let given = Given {
        full_width,
        ..Given::default()
    };
    framed(&mut cx, &given);
    (cx, view)
}

pub(super) fn framed(cx: &mut TestAppContext, given: &Given) {
    cx.host().stream::<FramingGiven>().send(Framing {
        given: conversations::frame::encode(given),
        hears: false,
        ..Framing::default()
    });
    cx.run_until_parked();
}

pub(super) fn work(conversation: u64, state: ActivityState) -> Working {
    Working {
        conversation,
        agent: 8,
        at: Address::of(a_page()).threaded(Some(2)),
        state,
    }
}

pub(super) fn at_work() -> Works {
    let works = Works::default();
    works.marks.replace(vec![work(52, ActivityState::Tools)]);
    works.now.replace(vec![turned(52, 3, "searching code")]);
    works
}

fn pressed(cx: &mut TestAppContext, key: &str) -> Vec<String> {
    cx.simulate_click(key);
    cx.run_until_parked();
    cx.host().visited(LinkPlace::Beside)
}

fn stands(cx: &TestAppContext, message: &str, part: &str) -> bool {
    cx.find(&format!("chat-message-{message}-{part}")).is_some()
}

#[test]
fn the_readers_own_words_stand_in_a_box_without_a_face_and_anyone_elses_under_a_name() {
    let works = Works::default();
    let (cx, _view) = drawn(true, page_wide(), Talk::new(), |cx| works.serve(cx));
    for (message, own) in [("m1", true), ("m2", false), ("m3", true)] {
        assert_eq!(stands(&cx, message, "own"), own, "{message}");
        assert_eq!(stands(&cx, message, "avatar"), !own, "{message}");
        assert_eq!(stands(&cx, message, "author"), !own, "{message}");
    }
    assert!(says(&cx, "chat-message-m1-own").contains(&"hello".to_owned()));
}

#[test]
fn what_a_message_takes_from_a_deleted_one_opens_as_that_ones_place_closes() {
    let desk = |talk: Talk, works: Works| at_a_desk(true, talk, |cx| works.serve(cx));
    let phone = |talk: Talk, works: Works| drawn(true, page_wide(), talk, |cx| works.serve(cx));
    let on: [(Opened, &str, bool); 2] = [(phone, "row", false), (desk, "body", true)];
    let cases = on
        .into_iter()
        .flat_map(|on| [(7, true, on), (9, false, on)]);
    for (author, own, (open, spaced, spaces_a_head)) in cases {
        let works = Works::default();
        let talk = Talk::new();
        let rows = [
            row(1, 8, "the update is out"),
            row(2, author, "first"),
            row(3, author, "and on"),
            row(4, author, "and on"),
        ];
        talk.rows.replace(rows.into());
        let (mut cx, _view) = open(talk.clone(), works);
        let top = |cx: &TestAppContext, message: &str| {
            let spaced = format!("chat-message-{message}-{spaced}");
            cx.style(&spaced).padding.top
        };
        let went_on = top(&cx, "m3");
        assert_eq!(top(&cx, "m2") != went_on, spaces_a_head);

        talk.rows.borrow_mut()[1].deleted = true;
        moved(&mut cx);
        for (taken, opens) in [
            ("parting-taken", true),
            ("head-taken", !own | spaces_a_head),
        ] {
            assert_eq!(stands(&cx, "m3", taken), opens, "{author} {taken}");
            assert!(!stands(&cx, "m4", taken), "{author} {taken}");
        }
        assert_eq!(stands(&cx, "m3", "author"), !own, "{author}");
        assert_eq!(top(&cx, "m3"), went_on, "its words stay where they were");
    }
}

fn first<T>(node: &Node, of: &impl Fn(&Node) -> Option<T>) -> Option<T> {
    of(node).or_else(|| node.children().iter().find_map(|child| first(child, of)))
}

fn face_and_name(cx: &TestAppContext, key: &str, name: &str) -> (Option<f32>, Option<f32>) {
    let styles = cx.styles();
    let style = |node: &Node| node.style().map(|at| styles[at].clone());
    let side = |node: &Node| drawn_px(style(node)?.size.width);
    let size = |node: &Node| {
        let says = (node.children().iter()).any(|child| child.text() == Some(name));
        let size = style(node).filter(|_| says)?.text.font_size?;
        drawn_px(Some(size.into()))
    };
    let node = cx.node(key);
    (first(node, &side), first(node, &size))
}

const MOST_A_HEAD_TAKES: f32 = 46.;

#[test]
fn a_message_begins_at_a_face_that_stands_out_and_no_taller_than_what_stands_beside_it() {
    let phone = |talk: Talk, works: Works| drawn(true, page_wide(), talk, |cx| works.serve(cx));
    let desk = |talk: Talk, works: Works| at_a_desk(true, talk, |cx| works.serve(cx));
    let (finger, pointer) = (view::design::TOUCH, view::design::POINTER);
    let on: [(Opened, &[&str], Type, Option<Type>); 2] = [
        (phone, &["row"], finger.body, Some(finger.caption)),
        (desk, &["body", "card"], pointer.body, None),
    ];
    for (open, spaced, words, time_under_the_name) in on {
        let talk = Talk::new();
        talk.rows.replace(vec![
            row(1, 9, "is it out?"),
            row(2, 8, "the update is out"),
        ]);
        let (mut cx, _view) = open(talk, Works::default());
        let (face, name) = face_and_name(&cx, "chat-message-m2-header", "ada");
        let px = |length: view::Rems| drawn_px(Some(length.into())).expect("a length");
        let (side, called) = (face.expect("a face"), name.expect("a name"));
        assert!(side > px(words.line_h()) * 1.3, "{side}");
        let direction = cx.style("chat-message-m2-header").flex_direction;
        let is_stacked = direction == Some(FlexDirection::Column);
        assert_eq!(is_stacked, time_under_the_name.is_some());
        let tall = match time_under_the_name {
            Some(time) => {
                assert_eq!(called, px(words.size), "no larger than its words");
                px(words.line_h()) + px(time.line_h())
            }
            None => {
                assert!(called > px(words.size), "{called}");
                side
            }
        };
        assert!(side <= tall, "{side} beside {tall}");
        let over = |part: &&str| {
            let style = cx.style(&format!("chat-message-m2-{part}"));
            drawn_px(style.padding.top.map(Into::into)).expect("space over it")
        };
        let over: f32 = spaced.iter().map(over).sum();
        assert!(over + tall <= MOST_A_HEAD_TAKES, "{over} over {tall}");

        cx.host()
            .stream::<LiveTracks>()
            .send(Watching::Announce(LiveAnnounce {
                by: 8,
                name: format!(
                    "typing/8/device/{}foot",
                    conversations::typing_part(&Address::of(a_page()))
                ),
                mode: LiveMode::Datagram,
                up: true,
            }));
        cx.run_until_parked();
        let typing = face_and_name(&cx, "chat-typing-Account(8)-None", "ada");
        assert_eq!(typing, (face, name), "who types stands as their post will");
    }
}

fn parting(cx: &TestAppContext, message: &str) -> Option<bool> {
    let key = format!("chat-message-{message}-parting");
    cx.find(&key)?;
    let style = cx.style(&key);
    assert_eq!(style.size.width, Some(view::relative(1.).into()));
    Some(style.border_widths.bottom.is_some())
}

#[test]
fn a_line_as_wide_as_the_list_stands_between_two_bare_messages_and_space_beside_the_readers_own() {
    let on: [Opened; 2] = [
        |talk, works| drawn(true, page_wide(), talk, |cx| works.serve(cx)),
        |talk, works| at_a_desk(true, talk, |cx| works.serve(cx)),
    ];
    for open in on {
        let talk = Talk::new();
        talk.rows.replace(vec![
            row(1, 8, "the update is out"),
            row(2, 8, "and what it holds"),
            row(3, 7, "thanks"),
            row(4, 8, "anything else?"),
        ]);
        let (mut cx, _view) = open(talk, Works::default());
        let messages = ["m1", "m2", "m3", "m4"];
        assert_eq!(
            messages.map(|message| parting(&cx, message)),
            [None, Some(true), Some(false), Some(false)]
        );
        assert!(stands(&cx, "m2", "author"), "a post of its own");

        framed(&mut cx, &Given::default());
        assert_eq!(messages.map(|message| parting(&cx, message)), [None; 4]);
        assert!(!stands(&cx, "m2", "avatar"), "it goes on under m1's name");
    }
}

#[test]
fn the_first_drawn_has_its_line_before_the_page_above_it_lands() {
    for touch in [true, false] {
        let talk = Talk::new();
        (talk.rows).replace((1..=3).map(|seq| row(seq, 8, "an answer")).collect());
        let works = Works::default();
        let (mut cx, view) = drawn(true, page_wide(), talk, |cx| works.serve(cx));
        cx.simulate_touch(touch);
        cx.run_until_parked();
        for (has_older, first) in [(true, "m2"), (false, "m1")] {
            cx.update(&view, |chat, _, cx| {
                let room = chat.room.as_mut().expect("the room it reads");
                room.has_older = has_older;
                let opens_with_older_ones_unread = has_older;
                if opens_with_older_ones_unread {
                    *chat.timeline_drawn.borrow_mut() = crate::Drawn::default();
                }
                cx.notify();
            });
            cx.run_until_parked();
            let rows = ["m1", "m2", "m3"].map(|message| stands(&cx, message, "author"));
            assert_eq!(rows, [first == "m1", true, true]);
            assert_eq!(parting(&cx, "m2"), Some(true), "first is {first}");
        }
        assert_eq!(parting(&cx, "m1"), None, "nothing is over it");
    }
}

#[test]
fn no_line_stands_where_a_day_or_a_threads_count_of_replies_parts_two_already() {
    for touch in [true, false] {
        let talk = Talk::new();
        talk.rows.replace(vec![
            row(1, 8, "yesterday's"),
            MsgRow {
                time: NOW,
                ..row(2, 8, "today's")
            },
        ]);
        let reply = |seq| MsgRow {
            thread: Some(2),
            ..row(seq, 8, "a reply")
        };
        talk.replies.replace(vec![reply(5), reply(6)]);
        let works = Works::default();
        let (mut cx, _view) = drawn(true, page_wide(), talk, |cx| works.serve(cx));
        cx.simulate_touch(touch);
        cx.run_until_parked();
        assert!(cx.find("chat-day-m2").is_some());
        assert_eq!(parting(&cx, "m2"), None);

        cx.host().stream::<HostRoute>().send(a_whole_page_thread(2));
        cx.run_until_parked();
        assert_eq!(parting(&cx, "m5"), None);
        assert_eq!(parting(&cx, "m6"), Some(true));
    }
}

#[test]
fn off_every_message_stands_beside_its_face_and_what_is_under_way_stands_under_it() {
    let works = at_work();
    let (cx, _view) = drawn(false, page_wide(), Talk::new(), |cx| works.serve(cx));
    for message in ["m1", "m2", "m3"] {
        assert!(!stands(&cx, message, "own"), "{message}");
        assert!(stands(&cx, message, "avatar"), "{message}");
    }
    assert!(cx.find(IN_THE_ROOM).is_none());
    assert!(stands(&cx, "m2", "marks"));
}

#[test]
fn one_line_over_the_field_says_who_does_what_and_a_press_opens_that_work() {
    let works = at_work();
    for (route, strip) in [
        (page_wide(), IN_THE_ROOM),
        (a_whole_page_thread(2), IN_THE_THREAD),
    ] {
        let (mut cx, _view) = drawn(true, route, Talk::new(), |cx| works.serve(cx));
        assert_eq!(says(&cx, strip), ["ada", "searching code"]);
        assert!(!stands(&cx, "m2", "marks"), "and nowhere else");
        assert!(cx.find(&format!("{strip}-fold")).is_none());
        let running = working_view::mark_key(&work(52, ActivityState::Tools).work());
        let opened = pressed(&mut cx, &format!("chat-working-{running}"));
        assert_eq!(opened.len(), 1, "{opened:?}");
        assert!(opened[0].ends_with("/8/~52"), "{opened:?}");
    }
}

fn stood(at: Address) -> Stood {
    Stood {
        is_a_room: at.resource.kind == ::chat::ROOM,
        at,
    }
}

fn asked(by: u64, seq: u64, thread: Option<u64>) -> Option<AskedIn> {
    Some(AskedIn {
        by: Principal::Account(by),
        place: stood(Address::of(a_page()).threaded(thread)),
        seq,
    })
}

fn on(place: conversations::Resource, topic: &str) -> Work {
    Work {
        held_for: Some(stood(Address::of(place))),
        topic: Some(topic.into()),
        asked: asked(7, 12, Some(2)),
        ..Work::of(8, 52)
    }
}

/// `ada` at work in the thread under m2, which `eddy` answered four minutes ago.
fn asked_in_a_thread(work: Work) -> (Works, Talk) {
    let works = at_work();
    works.works.replace(vec![work]);
    let talk = Talk::new();
    works.talk.replace(Some(talk.clone()));
    talk.replies.replace(vec![MsgRow {
        thread: Some(2),
        time: NOW - 4 * 60_000,
        ..row(12, 7, "On the phone too?\nIt is cut there.")
    }]);
    (works, talk)
}

#[test]
fn a_row_says_the_work_by_the_words_that_gave_it_and_never_by_those_its_pane_opens_with() {
    for at in [Address::of(a_page()), at()] {
        let (works, talk) = asked_in_a_thread(Work {
            asked: asked(7, 12, Some(2)).map(|asked| AskedIn {
                place: stood(at.threaded(Some(2))),
                ..asked
            }),
            ..on(a_page(), "Reading the thread")
        });
        talk.rows.borrow_mut()[1] = row(2, 9, "hi there");
        talk.stands_at.replace(Some(at.clone()));
        let answering = |root, state| Working {
            at: at.clone().threaded(Some(root)),
            ..work(52, state)
        };
        let running = answering(2, ActivityState::Tools);
        let held = answering(3, ActivityState::Held);
        works.marks.replace(vec![running.clone(), held]);
        let route = conversations::link::path(&at, None).join("/");
        let (mut cx, _view) = drawn(true, route, talk, |cx| works.serve(cx));
        assert_eq!(says(&cx, IN_THE_ROOM), ["ada", "hi there", "+1"], "{at:?}");
        cx.simulate_click(&format!("{IN_THE_ROOM}-fold"));
        cx.run_until_parked();
        let said = says(&cx, IN_THE_ROOM);
        let rows = [
            "hi there",
            "ada · searching code · asked 4m ago",
            "a third",
            "ada · received, waiting its turn",
        ];
        assert_eq!(said[1..], rows, "{at:?} {said:?}");
        let running = working_view::mark_key(&running.work());
        let row = cx.interactivity(&format!("chat-working-{running}"));
        let heard = row.aria.label.as_deref().unwrap_or_default();
        let open = "Open hi there, ada · searching code, asked 4 minutes ago";
        assert_eq!(heard, open);
    }

    // where `ada` itself opened the thread, what it was asked there comes first in the room too
    for (route, strip) in [
        (page_wide(), IN_THE_ROOM),
        (a_whole_page_thread(2), IN_THE_THREAD),
    ] {
        let (works, talk) = asked_in_a_thread(on(a_page(), "Reading the thread"));
        let (cx, _view) = drawn(true, route, talk, |cx| works.serve(cx));
        let words = "On the phone too? It is cut there.";
        assert_eq!(says(&cx, strip), ["ada", words, "searching code"]);
    }
}

#[test]
fn work_is_called_by_its_topic_where_its_pane_says_the_rest_and_by_its_agent_where_nothing_does() {
    let ops = conversations::Resource::new("ducktape-industries/chat", "room", "ops");
    let elsewhere = AskedIn {
        place: stood(Address::of(ops).threaded(Some(2))),
        ..asked(7, 12, Some(2)).expect("an ask")
    };
    for said_last in [asked(7, 2, None), Some(elsewhere), None] {
        for (topic, line) in [
            (
                "Relinking the card",
                &["ada", "Relinking the card", "searching code"][..],
            ),
            (" ", &["ada", "searching code"]),
        ] {
            let (works, talk) = asked_in_a_thread(Work {
                asked: said_last.clone(),
                ..on(a_page(), topic)
            });
            let (cx, _view) = drawn(true, a_whole_page_thread(2), talk, |cx| works.serve(cx));
            assert_eq!(says(&cx, IN_THE_THREAD), line);
        }
    }
}

#[test]
fn work_bound_to_a_thing_is_called_as_that_thing_wherever_it_answers() {
    let task = conversations::Resource::new(super::linked::TASK, "task", "7");
    for (route, strip) in [
        (page_wide(), IN_THE_ROOM),
        (a_whole_page_thread(2), IN_THE_THREAD),
    ] {
        let (works, talk) = asked_in_a_thread(on(task.clone(), "Relinking the card"));
        let (cx, _view) = drawn(true, route, talk, |cx| works.serve(cx));
        assert_eq!(says(&cx, strip), ["ada", "Task 7", "searching code"]);
    }
}

#[test]
fn work_that_says_nothing_of_itself_is_called_by_the_thread_it_answers_in() {
    let (works, talk) = asked_in_a_thread(on(a_page(), "Reading the thread"));
    works.works.borrow_mut().clear();
    let (cx, _view) = drawn(true, page_wide(), talk, |cx| works.serve(cx));
    assert_eq!(
        says(&cx, IN_THE_ROOM),
        ["ada", "hi there", "searching code"]
    );
}

#[test]
fn with_nothing_under_way_no_line_stands_over_the_field() {
    let works = Works::default();
    let (cx, _view) = drawn(true, page_wide(), Talk::new(), |cx| works.serve(cx));
    assert!(cx.find(IN_THE_ROOM).is_none());
}

#[test]
fn the_line_over_the_field_keeps_its_room_as_the_work_ends_until_the_reader_leaves() {
    for touch in [true, false] {
        for floats_on in [None, Some(super::floating::STANDS)] {
            let works = at_work();
            let (mut cx, _view) = match touch {
                true => drawn(true, page_wide(), Talk::new(), |cx| works.serve(cx)),
                false => at_a_desk(true, Talk::new(), |cx| works.serve(cx)),
            };
            cx.host().stream::<HostVisible>().send(true);
            let given = Given {
                full_width: true,
                floats_on,
                ..Given::default()
            };
            framed(&mut cx, &given);
            let tall = |cx: &TestAppContext| {
                let laid = view::testing::laid::laid(cx.node(IN_THE_ROOM), cx.styles(), 402.);
                laid.place(IN_THE_ROOM).expect("it is drawn").height()
            };
            let on = format!("touch {touch}, floats {}", given.floats_on.is_some());
            let at_work = tall(&cx);
            assert!(at_work > 0., "{on}");

            works.marks.borrow_mut().clear();
            cx.host().stand::<agents_trait::Asked>().moved();
            cx.run_until_parked();
            assert!(says(&cx, IN_THE_ROOM).is_empty(), "{on}");
            assert_eq!(tall(&cx), at_work, "{on}");

            for visible in [false, true] {
                cx.host().stream::<HostVisible>().send(visible);
                cx.run_until_parked();
            }
            assert!(cx.find(IN_THE_ROOM).is_none(), "{on}");
        }
    }
}

#[test]
fn an_agent_at_work_is_said_before_one_that_waits_its_turn() {
    let works = at_work();
    let held = work(41, ActivityState::Held);
    works.marks.borrow_mut().insert(0, held);
    let (mut cx, _view) = drawn(true, page_wide(), Talk::new(), |cx| works.serve(cx));
    let folded = ["ada", "searching code", "+1"];
    assert_eq!(says(&cx, IN_THE_ROOM), folded);

    let fold = format!("{IN_THE_ROOM}-fold");
    cx.simulate_click(&fold);
    cx.run_until_parked();
    let said = says(&cx, IN_THE_ROOM);
    let both = ["ada", "searching code", "ada", "received, waiting its turn"];
    assert_eq!(said[1..], both, "{said:?}");
    let room = format!("{IN_THE_ROOM}-room");
    let motion = cx.interactivity(&room).motion.clone();
    assert!(motion.is_some_and(|motion| motion.height.is_some()));
    assert!(!cx.node(&room).children().is_empty());

    cx.simulate_click(&fold);
    cx.run_until_parked();
    assert_eq!(says(&cx, IN_THE_ROOM), folded);
    assert!(cx.node(&room).children().is_empty());
}

fn inked(cx: &TestAppContext, node: &Node, ink: view::Hsla) -> usize {
    let own = node.style().and_then(|style| cx.styles()[style].text.color);
    let within = node.children().iter().map(|child| inked(cx, child, ink));
    usize::from(own == Some(ink)) + within.sum::<usize>()
}

#[test]
fn an_agent_that_stopped_is_red_over_the_field_and_a_press_opens_its_work() {
    for touch in [true, false] {
        let works = at_work();
        let (mut cx, view) = match touch {
            true => drawn(true, page_wide(), Talk::new(), |cx| works.serve(cx)),
            false => at_a_desk(true, Talk::new(), |cx| works.serve(cx)),
        };
        let red = cx.update(&view, |_, _, cx| cx.global::<Theme>().danger);
        let reds = |cx: &TestAppContext| inked(cx, cx.node(IN_THE_ROOM), red);
        assert_eq!(reds(&cx), 0, "touch {touch}");

        let stopped = work(41, ActivityState::Stopped);
        works.marks.borrow_mut().push(stopped.clone());
        cx.host().stand::<agents_trait::Asked>().moved();
        cx.run_until_parked();
        cx.simulate_click(&format!("{IN_THE_ROOM}-fold"));
        cx.run_until_parked();
        let said = says(&cx, IN_THE_ROOM);
        let both = ["ada", "searching code", "ada", "stopped"];
        assert_eq!(said[1..], both, "touch {touch} {said:?}");
        assert_eq!(reds(&cx), 1, "its row alone, touch {touch}");

        works.marks.borrow_mut().remove(0);
        cx.host().stand::<agents_trait::Asked>().moved();
        cx.run_until_parked();
        assert_eq!(says(&cx, IN_THE_ROOM), ["ada", "stopped"], "touch {touch}");
        assert_eq!(reds(&cx), 1, "touch {touch}");
        let stopped = working_view::mark_key(&stopped.work());
        let opened = pressed(&mut cx, &format!("chat-working-{stopped}"));
        assert!(opened[0].ends_with("/8/~41"), "touch {touch} {opened:?}");
    }
}

#[test]
fn work_past_what_was_read_is_offered_whether_or_not_any_read_is_the_panes() {
    let elsewhere = |conversation| Working {
        at: Address::of(a_page()).threaded(Some(1)),
        ..work(conversation, ActivityState::Tools)
    };
    for is_read in [true, false] {
        let works = at_work();
        let others = (100..160).map(elsewhere);
        let at = usize::from(is_read);
        works.marks.borrow_mut().splice(at..at, others);
        let (mut cx, _view) = drawn(true, a_whole_page_thread(2), Talk::new(), |cx| {
            works.serve(cx);
        });
        if is_read {
            assert_eq!(says(&cx, IN_THE_THREAD), ["ada", "searching code", "more"]);
            cx.simulate_click(&format!("{IN_THE_THREAD}-fold"));
            cx.run_until_parked();
        } else {
            assert_eq!(says(&cx, IN_THE_THREAD), ["Show more"]);
        }
        cx.simulate_click("working-more-Thread(2)");
        cx.run_until_parked();
        assert_eq!(says(&cx, IN_THE_THREAD), ["ada", "searching code"]);
    }
}

#[test]
fn a_threads_line_unfolds_to_its_unfinished_work_and_a_press_opens_one() {
    let works = at_work();
    works.standings.replace(vec![
        (6, standing(Stage::UnderWay, 1)),
        (7, standing(Stage::Waiting { on: On::Account(7) }, 90)),
    ]);
    works.there.replace(vec![(6, bound(true, None))]);
    let talk = Talk::new();
    for (seq, n) in [(10, 6), (11, 7)] {
        let reply = MsgRow {
            thread: Some(2),
            ..row(seq, 8, "")
        };
        talk.replies.borrow_mut().push(linking(reply, &task(n)));
    }
    let (mut cx, _view) = drawn(true, a_whole_page_thread(2), talk, |cx| works.serve(cx));
    assert_eq!(says(&cx, IN_THE_THREAD), ["ada", "searching code", "+2"]);
    assert!(cx.find("chat-thread-2-foot").is_none(), "one line, not two");

    cx.simulate_click(&format!("{IN_THE_THREAD}-fold"));
    cx.run_until_parked();
    let said = says(&cx, IN_THE_THREAD);
    let titles: Vec<&String> = said
        .iter()
        .filter(|said| said.starts_with("Task"))
        .collect();
    assert_eq!(titles, ["Task 7", "Task 6"], "{said:?}");
    let first = cx.interactivity(&format!("{IN_THE_THREAD}-0"));
    let heard = first.aria.label.as_deref().unwrap_or_default();
    assert!(heard.ends_with(", 1 hour ago"), "{heard}");
    let opened = pressed(&mut cx, &format!("{IN_THE_THREAD}-0"));
    assert_eq!(opened, [task(7)]);
}

#[test]
fn who_a_linked_tasks_row_names_is_said_there_alone_and_whoever_it_does_not_name_beside_it() {
    let works = at_work();
    works
        .standings
        .replace(vec![(6, standing(Stage::UnderWay, 1))]);
    let task_6 = conversations::Resource::new(super::linked::TASK, "task", "6");
    let at_task_6 = |conversation| Work {
        conversation,
        ..on(task_6.clone(), "Relinking the card")
    };
    works.works.replace([41, 43].map(at_task_6).to_vec());
    works.there.replace(vec![(6, bound(true, None))]);
    works.marks.replace(vec![work(41, ActivityState::Tools)]);
    let talk = Talk::new();
    let reply = MsgRow {
        thread: Some(2),
        ..row(10, 8, "")
    };
    talk.replies.replace(vec![linking(reply, &task(6))]);
    let (mut cx, _view) = drawn(true, a_whole_page_thread(2), talk, |cx| works.serve(cx));
    assert_eq!(says(&cx, IN_THE_THREAD), ["ada", "Task 6"]);

    let ada = |is_at_work| bound(is_at_work, None);
    let bo = Work::of(9, 43);
    let moved_long_ago = Now {
        moved: Some(0),
        ..Now::of(43, ActivityState::Tools)
    };
    works.now.borrow_mut().push(moved_long_ago);
    let bos = Working {
        agent: 9,
        ..work(43, ActivityState::Tools)
    };
    let running = work(41, ActivityState::Tools);
    for (there, marks, line) in [
        (
            vec![ada(true), bo],
            vec![running.clone(), bos],
            ["bo", "Task 6", "+1"],
        ),
        (vec![ada(false)], vec![running], ["ada", "Task 6", "+1"]),
        (
            vec![ada(true)],
            vec![work(41, ActivityState::Held)],
            ["ada", "received, waiting its turn", "+1"],
        ),
    ] {
        let there = there.into_iter().map(|bound| (6, bound));
        works.there.replace(there.collect());
        works.marks.replace(marks);
        cx.host().stand::<agents_trait::Asked>().moved();
        cx.run_until_parked();
        assert_eq!(says(&cx, IN_THE_THREAD), line);
    }
}

fn screen() -> Block {
    Block::Code {
        lang: Some("json-render".into()),
        text: r#"{"root":"said","elements":{"said":{"type":"Text","props":{"text":"92%"}}}}"#
            .into(),
    }
}

fn paragraph(text: &str, mark: Option<Mark>) -> Block {
    Block::Paragraph(vec![Span {
        text: text.into(),
        marks: mark.into_iter().collect(),
    }])
}

fn of(from: u64, seq: u64, blocks: Vec<Block>) -> MsgRow {
    MsgRow {
        blocks,
        ..row(seq, from, "said in blocks")
    }
}

#[test]
fn a_links_card_stands_in_a_line_and_a_screen_between_two_rules_on_no_ground() {
    for full_width in [true, false] {
        let works = Works::default();
        let talk = Talk::new();
        let words = paragraph("how wide the words are", None);
        talk.rows.replace(vec![
            linking(row(1, 8, ""), &task(7)),
            of(8, 2, vec![words, screen()]),
        ]);
        let (cx, _view) = drawn(full_width, page_wide(), talk, |cx| works.serve(cx));
        let card = cx.style("chat-message-m1-block-0-embed-0-card");
        assert!(card.border_widths.left.is_some());
        let screen = cx.style("chat-message-m2-block-1-spec");
        let rules = [screen.border_widths.top, screen.border_widths.bottom];
        assert_eq!(rules.map(|rule| rule.is_some()), [full_width; 2]);
        assert!(screen.border_widths.left.is_none());
        assert!(screen.background.is_none());
    }
}

#[test]
fn a_line_that_is_only_a_link_gives_way_to_its_card_and_words_of_ones_own_stay() {
    for (full_width, touch) in [(true, true), (true, false), (false, true), (false, false)] {
        let works = Works::default();
        let talk = Talk::new();
        let link = task(7);
        let named = paragraph("the task", Some(Mark::Link(link.clone())));
        talk.rows
            .replace(vec![linking(row(1, 8, ""), &link), of(8, 2, vec![named])]);
        let (mut cx, _view) = drawn(full_width, page_wide(), talk, |cx| works.serve(cx));
        cx.simulate_touch(touch);
        cx.run_until_parked();
        for message in ["m1", "m2"] {
            assert!(stands(&cx, message, "block-0-embed-0-card"), "{message}");
        }
        assert_eq!(stands(&cx, "m1", "block-0"), !full_width);
        assert!(stands(&cx, "m2", "block-0"));
    }
}

#[test]
fn the_readers_own_box_holds_words_alone_and_what_they_hand_over_stands_outside_it() {
    for touch in [true, false] {
        let works = Works::default();
        let talk = Talk::new();
        let link = task(7);
        let code = Block::Code {
            lang: Some("rust".into()),
            text: "fn main() {}".into(),
        };
        let asked = paragraph("could you look at this", None);
        let after = paragraph("it fails on a phone", None);
        let handed = paragraph(&link, Some(Mark::Link(link.clone())));
        talk.rows.replace(vec![
            of(7, 1, vec![asked, code, after]),
            of(7, 2, vec![handed]),
        ]);
        let (mut cx, _view) = drawn(true, page_wide(), talk, |cx| works.serve(cx));
        cx.simulate_touch(touch);
        cx.run_until_parked();
        let said = |cx: &TestAppContext, part: &str| says(cx, &format!("chat-message-m1-{part}"));
        assert_eq!(said(&cx, "own"), ["could you look at this"]);
        assert_eq!(said(&cx, "own-2"), ["it fails on a phone"]);
        assert!(!stands(&cx, "m2", "own"), "no words, so no box");
        for handed in ["m1-block-1-panel", "m2-block-0-embed-0-card"] {
            let key = format!("chat-message-{handed}");
            assert!(cx.find(&key).is_some(), "{handed}");
            assert!(has_the_whole_width(&cx, cx.root(), &key), "{handed}");
        }
    }
}

#[test]
fn what_a_fold_leaves_no_line_to_has_no_box_until_there_is_one() {
    for touch in [true, false] {
        let works = Works::default();
        let talk = Talk::new();
        let code = Block::Code {
            lang: None,
            text: "fn main() {}".into(),
        };
        let long = paragraph("a long account of it", None);
        let last = paragraph("and what came of it", None);
        talk.rows.replace(vec![of(7, 1, vec![long, code, last])]);
        let (mut cx, _view) = drawn(true, page_wide(), talk, |cx| works.serve(cx));
        cx.simulate_touch(touch);
        let given = Given {
            full_width: true,
            fold: true,
            ..Given::default()
        };
        framed(&mut cx, &given);
        let measured = |cx: &mut TestAppContext, run: usize, height: f32| {
            let sensor = format!("chat-message-m1-fold-{run}-measure");
            cx.simulate_bounds(&sensor, (0., 0.), (300., height));
            cx.run_until_parked();
        };
        measured(&mut cx, 0, 900.);
        measured(&mut cx, 1, 40.);
        measured(&mut cx, 2, 20.);
        assert!(stands(&cx, "m1", "own"));
        assert!(!stands(&cx, "m1", "own-2"), "no line left, so no box");
        assert!(cx.has_text("Show more"));
        measured(&mut cx, 0, 40.);
        assert!(stands(&cx, "m1", "own-2"));
        assert!(!cx.has_text("Show more"));
    }
}

#[test]
fn a_lists_number_of_any_length_stands_on_one_line() {
    for touch in [true, false] {
        let works = Works::default();
        let talk = Talk::new();
        let item = |number: &str| paragraph(&format!("{number}. {}", "in order ".repeat(40)), None);
        let numbers = ["7", "60", "1024"];
        talk.rows.replace(vec![of(8, 1, numbers.map(item).into())]);
        let (mut cx, _view) = drawn(true, page_wide(), talk, |cx| works.serve(cx));
        cx.simulate_touch(touch);
        cx.run_until_parked();
        let row = view::testing::laid::laid(cx.node("chat-message-m1-row"), cx.styles(), 360.);
        for number in numbers {
            let marker = format!("{number}.");
            let mut said = row.said().into_iter();
            let said = said.find(|said| said.says == marker).expect("its number");
            assert!(said.whole <= said.within.width(), "{touch}: {said:?}");
        }
    }
}

/// Between paragraphs there is a way that is no line, so a shut message ends where one of its lines does.
#[test]
fn a_shut_message_of_paragraphs_ends_under_a_whole_line() {
    for touch in [true, false] {
        let works = Works::default();
        let talk = Talk::new();
        let said = ["how it began", "what came of it", "what is left"];
        let said = said.map(|text| paragraph(text, None));
        talk.rows.replace(vec![of(7, 1, said.into())]);
        let (mut cx, _view) = drawn(true, page_wide(), talk, |cx| works.serve(cx));
        cx.simulate_touch(touch);
        let given = Given {
            full_width: true,
            fold: true,
            ..Given::default()
        };
        framed(&mut cx, &given);
        let ladder = view::design::ladder(touch);
        let line = drawn_px(Some(ladder.body.line_h().into())).expect("a line");
        let between = drawn_px(Some(view::design::space::XXS.into())).expect("a way");
        let measured = |cx: &mut TestAppContext, of: &str, height: f32| {
            let sensor = format!("chat-message-m1-fold-0-{of}");
            cx.simulate_bounds(&sensor, (0., 0.), (300., height));
            cx.run_until_parked();
        };
        let ends_at = |cx: &TestAppContext| {
            let height = cx.style("chat-message-m1-fold-0").max_size.height;
            drawn_px(height).expect("it is shut")
        };
        let piece = |at: usize| format!("piece-{at}");
        let ten_lines = ends_at(&cx);
        assert!(cx.find("chat-message-m1-fold-0-piece-0").is_none());
        let whole = 9. * line + 2. * between;
        measured(&mut cx, "measure", whole);
        assert_eq!(ends_at(&cx), ten_lines, "it stands whole");
        measured(&mut cx, "measure", 23. * line + 2. * between);
        measured(&mut cx, &piece(0), 2. * line);
        measured(&mut cx, &piece(1), 20. * line);
        let stands = ends_at(&cx);
        let lines = (stands - between) / line;
        assert!((lines - lines.round()).abs() < 0.05, "{touch}: {stands}");
        let is_short_by = (ten_lines - stands) / line;
        assert!((-0.05..1.5).contains(&is_short_by), "{touch}: {stands}");
        assert!(cx.has_text("Show more"));
    }
}

fn has_the_whole_width(cx: &TestAppContext, node: &Node, key: &str) -> bool {
    let style = |node: &Node| node.style().map(|id| &cx.styles()[id]);
    let whole = Some(view::relative(1.).into());
    let hugs = style(node).and_then(|style| style.align_items) == Some(AlignItems::FlexEnd);
    let within = node.children().iter().find(|child| holds(child, key));
    within.is_none_or(|child| {
        let is_whole = style(child).is_some_and(|style| style.size.width == whole);
        (is_whole || !hugs) && has_the_whole_width(cx, child, key)
    })
}

#[test]
fn a_threads_field_is_one_line_until_it_holds_something_to_send() {
    let works = Works::default();
    let route = a_whole_page_thread(2);
    let (mut cx, view) = drawn(true, route, Talk::new(), |cx| works.serve(cx));
    let key = format!("draft-{}/2", super::threads::room_of(&view));
    let field = format!("{key}/box");
    let height = |cx: &TestAppContext| cx.style(&field).size.height;
    assert!(height(&cx).is_some(), "one line");
    cx.simulate_input(&format!("{key}/editor"), "on it");
    cx.run_until_parked();
    assert_eq!(height(&cx), None, "as tall as what it holds");
    assert!(cx.find(&format!("{key}/to-channel")).is_some());
}

fn written_from_a_task(messages: &[&str]) -> Work {
    let task = Address::of_root_key("ducktape-industries/task task 1952");
    let wrote = messages.iter().map(|message| Wrote {
        message: (*message).to_owned(),
        made: None,
    });
    Work {
        held_for: task.map(stood),
        wrote: wrote.collect(),
        ..Work::of(8, 12)
    }
}

#[test]
fn where_a_post_was_written_opens_from_its_name() {
    let talk = Talk::new();
    talk.rows
        .replace(vec![row(1, 8, "the first"), row(2, 8, "the next")]);
    let (mut cx, _view) = drawn(true, page_wide(), talk, |cx| {
        agents_are_at(cx, || Agents {
            works: vec![written_from_a_task(&["m1", "m2"])],
            ..Agents::default()
        });
    });
    debug::debug(&mut cx, true);
    let on_the_line = |cx: &TestAppContext| (cx.texts().iter()).any(|text| text.contains("1952"));
    assert!(!on_the_line(&cx), "{:?}", cx.texts());

    for message in ["m1", "m2"] {
        cx.simulate_click(&format!("chat-message-{message}-author"));
        cx.run_until_parked();
        let about = says(&cx, &format!("chat-message-{message}-about"));
        for part in ["task 1952", "C12"] {
            assert!(about.iter().any(|said| said.contains(part)), "{about:?}");
        }
        cx.simulate_dismiss("chat-card-sheet");
        cx.run_until_parked();
    }
}

fn off(ground: view::Hsla, laid: view::Hsla) -> f32 {
    let (seen, ground) = (Rgba::from(ground.blend(laid)), Rgba::from(ground));
    (seen.g - ground.g).abs()
}

#[test]
fn a_links_card_stands_off_its_row_when_the_row_lights() {
    for (full_width, touch) in [(true, true), (true, false), (false, true), (false, false)] {
        let works = Works::default();
        let talk = Talk::new();
        (talk.rows).replace(vec![linking(row(1, 8, ""), &task(7))]);
        let (mut cx, view) = drawn(full_width, page_wide(), talk, |cx| works.serve(cx));
        cx.simulate_touch(touch);
        cx.run_until_parked();
        let theme = cx.update(&view, |_, _, cx| *cx.global::<Theme>());
        let card = cx.style("chat-message-m1-block-0-embed-0-card");
        let line = card.border_color.expect("the card's line");
        let fill = cx.style("chat-message-m1-block-0-embed-0-link");
        let fill = fill.background.as_ref().and_then(|fill| fill.color());
        assert_eq!(fill, Some(theme.background.into()), "the page's own colour");
        for lit in [theme.surface_raised, theme.accent_soft] {
            assert!(off(lit, line) > off(theme.background, line) / 2.);
        }
    }
}

fn holds(node: &Node, key: &str) -> bool {
    node.key() == Some(key) || node.children().iter().any(|child| holds(child, key))
}

#[derive(Debug, PartialEq)]
struct Stands {
    whole_up_to: Option<view::Length>,
    ends_at_the_right: bool,
}

fn card_stands(cx: &TestAppContext, card: &str) -> Stands {
    let style = cx.style(&format!("{card}-link"));
    assert_eq!(
        style.max_size.width,
        Some(view::relative(1.).into()),
        "{card}"
    );
    Stands {
        whole_up_to: style.size.width,
        ends_at_the_right: style.margin.left == Some(view::Length::Auto),
    }
}

#[test]
fn a_links_card_is_as_wide_as_a_links_preview_and_as_a_reading_column_once_open() {
    for (full_width, touch) in [(true, true), (true, false), (false, true), (false, false)] {
        let works = Works::default();
        let talk = Talk::new();
        let rows =
            [(1, 8, 7), (2, 7, 8)].map(|(seq, from, n)| linking(row(seq, from, ""), &task(n)));
        talk.rows.replace(rows.to_vec());
        talk.linking.replace(vec![conversations::Linking {
            root: 1,
            seq: 1,
            link: task(9),
        }]);
        let (mut cx, _view) = drawn(full_width, page_wide(), talk, |cx| works.serve(cx));
        cx.simulate_touch(touch);
        cx.simulate_resize(1100., 780.);
        cx.run_until_parked();
        let written = "chat-message-m1-block-0-embed-0".to_owned();
        let told = format!("chat-message-m1-linking-{}", task(9));
        let own = "chat-message-m2-block-0-embed-0".to_owned();
        for (card, is_own) in [(written, false), (told, false), (own, true)] {
            let stands = |widest: view::Rems| Stands {
                whole_up_to: Some(widest.into()),
                ends_at_the_right: is_own && full_width,
            };
            assert_eq!(card_stands(&cx, &card), stands(design::widths::DETAIL));
            cx.simulate_click(&format!("{card}-unfold"));
            cx.run_until_parked();
            assert_eq!(card_stands(&cx, &card), stands(crate::ui::full::COLUMN));
            cx.simulate_click(&format!("{card}-unfold"));
            cx.run_until_parked();
            assert_eq!(card_stands(&cx, &card), stands(design::widths::DETAIL));
        }
    }
}

fn quoting(seq: u64) -> Block {
    let link = links::message_link(&session().chain_id, &Address::of(a_page()).place_key(), seq);
    crate::quoting::block(&link.expect("a message's link"))
}

const PANE: f32 = 360.;

fn place(cx: &TestAppContext, message: &str, part: &str) -> view::testing::laid::Place {
    let row = cx.node(&format!("chat-message-{message}-row"));
    let row = view::testing::laid::laid(row, cx.styles(), PANE);
    let part = format!("chat-message-{message}-{part}");
    row.place(&part).unwrap_or_else(|| panic!("{part}"))
}

#[test]
fn what_the_readers_own_words_quote_ends_where_they_do_and_is_as_wide_as_what_it_says() {
    for touch in [true, false] {
        let works = Works::default();
        let talk = Talk::new();
        let why = || paragraph("why is that so?", None);
        let long = "the whole of it, told again ".repeat(20);
        talk.rows.replace(vec![
            of(8, 1, vec![paragraph("it broke", None)]),
            of(8, 3, vec![paragraph(&long, None)]),
            of(8, 4, vec![quoting(1), why()]),
            of(7, 5, vec![quoting(1), quoting(4), why()]),
            of(7, 6, vec![quoting(1)]),
            of(7, 7, vec![quoting(3), why()]),
        ]);
        let (mut cx, _view) = drawn(true, page_wide(), talk, |cx| works.serve(cx));
        cx.simulate_touch(touch);
        cx.run_until_parked();
        let words = place(&cx, "m5", "own");
        let whole = place(&cx, "m7", "block-0");
        assert_eq!(
            whole.right, words.right,
            "{touch}: a long one takes the line"
        );
        assert!(whole.width() > PANE * 0.8, "{touch}: {whole:?}");
        for (message, block) in [("m5", "block-0"), ("m5", "block-1"), ("m6", "block-0")] {
            let quote = place(&cx, message, block);
            assert_eq!(quote.right, words.right, "{touch}: {message} {block}");
            assert!(
                quote.width() < PANE / 2.,
                "{touch}: {message} {block} {quote:?}"
            );
        }
        let theirs = place(&cx, "m4", "block-0");
        assert_eq!(theirs.left, place(&cx, "m4", "block-1").left, "{touch}");
        assert_eq!(theirs.width(), whole.width(), "{touch}: anyone else's");
    }
}

#[test]
fn what_a_quote_of_the_readers_own_holds_stands_as_the_words_it_quotes_do() {
    for touch in [true, false] {
        let works = Works::default();
        let talk = Talk::new();
        let link = task(7);
        let named = || paragraph("the task", Some(Mark::Link(link.clone())));
        let folding = Block::Details {
            summary: Vec::new(),
            blocks: vec![screen()],
        };
        talk.rows.replace(vec![
            of(8, 1, vec![named()]),
            of(8, 3, vec![paragraph("it says", None), screen()]),
            of(7, 4, vec![quoting(1), named()]),
            of(7, 5, vec![quoting(3), named()]),
            of(8, 6, vec![paragraph("it says", None), folding]),
            of(7, 7, vec![quoting(6), named()]),
        ]);
        let (mut cx, _view) = drawn(true, page_wide(), talk, |cx| works.serve(cx));
        cx.simulate_touch(touch);
        cx.run_until_parked();
        let words = place(&cx, "m4", "own");
        let source = format!("block-0{}", crate::quoting::QUOTED_SOURCE);
        let (quote, quoted) = (
            place(&cx, "m4", "block-0"),
            place(&cx, "m4", &format!("{source}-block-0")),
        );
        let card = place(&cx, "m4", &format!("{source}-block-0-embed-0-link"));
        assert_eq!(
            (quote.right, card.left),
            (words.right, quoted.left),
            "{touch}"
        );
        assert!(
            card.width() > PANE * 0.8,
            "{touch}: a card in a quote keeps its width"
        );
        let card = place(&cx, "m4", "block-1-embed-0-link");
        assert_eq!(card.right, words.right, "{touch}: a card under their words");
        let holds_a_figure = place(&cx, "m5", "block-0");
        assert_eq!(holds_a_figure.right, words.right, "{touch}");
        assert!(
            holds_a_figure.width() > PANE * 0.8,
            "{touch}: a figure takes the line"
        );
        let folded = place(&cx, "m7", "block-0");
        assert_eq!(folded.right, words.right, "{touch}");
        assert!(folded.width() < PANE / 2., "{touch}: a figure not shown");
        cx.simulate_click(&format!("chat-message-m7-{source}-block-1-summary"));
        cx.run_until_parked();
        let unfolded = place(&cx, "m7", "block-0");
        assert_eq!(unfolded.width(), holds_a_figure.width(), "{touch}: shown");
    }
}

type Desk = (TestAppContext, Entity<Conversation>);
type Opened = fn(Talk, Works) -> Desk;

pub(super) fn at_a_desk(
    full_width: bool,
    talk: Talk,
    serve: impl FnOnce(&mut TestAppContext),
) -> Desk {
    let (mut cx, view) = drawn(full_width, page_wide(), talk, serve);
    cx.simulate_touch(false);
    cx.simulate_resize(1100., 780.);
    cx.run_until_parked();
    (cx, view)
}

#[test]
fn on_a_desktop_words_the_days_line_and_the_field_begin_at_one_edge_and_bare_words_open_a_thread() {
    let edge = |cx: &TestAppContext, key: &str| {
        drawn_px(cx.style(key).padding.left.map(Into::into)).expect("how far in it is set")
    };
    for full_width in [true, false] {
        let works = Works::default();
        let talk = Talk::new();
        talk.rows
            .borrow_mut()
            .iter_mut()
            .for_each(|row| row.time = NOW);
        talk.replies.borrow_mut().push(MsgRow {
            thread: Some(1),
            time: NOW,
            ..row(5, 8, "the one reply")
        });
        let (cx, _view) = at_a_desk(full_width, talk, |cx| works.serve(cx));
        let words = edge(&cx, "chat-message-m1-card");
        for others in ["chat-day-m1", "chat-room-compose"] {
            assert_eq!(edge(&cx, others) == words, full_width, "{others}");
        }
        let replies = cx.style("chat-message-m1-replies");
        assert_eq!(replies.border_widths.left.is_none(), full_width);
        assert!(cx.has_text("1 reply"));
    }
}

#[test]
fn an_embedders_row_begins_where_the_messages_do() {
    let edge = |cx: &TestAppContext, key: &str| {
        drawn_px(cx.style(key).padding.left.map(Into::into)).expect("how far in it is set")
    };
    for (touch, message) in [
        (true, "chat-message-m1-row"),
        (false, "chat-message-m1-card"),
    ] {
        let said = Row {
            pieces: vec![Piece::Said("Out by noon.".into())],
            ..hosted_row("said", 4_000_000_000_000)
        };
        let rows = Rows {
            items: vec![hosted_row("told", 4_000_000_000_001), said],
            ..Rows::default()
        };
        let serve = |cx: &mut TestAppContext| {
            rows_answered(cx, rows);
        };
        let (mut cx, _view) = match touch {
            true => drawn(true, page_wide(), Talk::new(), serve),
            false => at_a_desk(true, Talk::new(), serve),
        };
        let given = Given {
            full_width: true,
            rows: Some(1),
            ..Given::default()
        };
        framed(&mut cx, &given);
        let words = edge(&cx, message);
        for row in ["hosted-said", "hosted-told"] {
            assert_eq!(edge(&cx, row), words, "{row}, touch {touch}");
        }
    }
}

#[test]
fn on_a_desktop_the_readers_own_words_stand_in_a_box_and_only_they_have_no_name_to_press() {
    for full_width in [true, false] {
        let works = at_work();
        let talk = Talk::new();
        (talk.rows).replace(vec![row(1, 8, "the update is out"), row(2, 7, "thanks")]);
        let (mut cx, view) = at_a_desk(full_width, talk, |cx| works.serve(cx));
        assert_eq!(stands(&cx, "m2", "own"), full_width);
        assert_eq!(stands(&cx, "m2", "avatar"), !full_width);
        assert!(!stands(&cx, "m1", "own"));
        assert!(stands(&cx, "m1", "avatar"), "a name keeps its face");
        assert_eq!(cx.find(IN_THE_ROOM).is_some(), full_width);
        let names = cx.update(&view, |chat, _, _| {
            let pressed = |message: &crate::message::ChatMessage| {
                let controls = crate::ui::message::controls(chat, message, Pane::Timeline);
                (controls.iter()).any(|control| matches!(control, crate::Control::Profile(_)))
            };
            (chat.messages(Pane::Timeline).iter())
                .map(pressed)
                .collect::<Vec<_>>()
        });
        assert_eq!(names, [true, !full_width]);
    }
}

#[test]
fn a_post_of_no_words_has_the_line_its_block_will_stand_on_over_what_it_hands_over() {
    let works = Works::default();
    let talk = Talk::new();
    let link = task(7);
    let handed = paragraph(&link, Some(Mark::Link(link.clone())));
    talk.rows.replace(vec![MsgRow {
        height: 0,
        ..of(7, 1, vec![handed])
    }]);
    let (mut cx, _view) = at_a_desk(true, talk, |cx| works.serve(cx));
    let line = |cx: &TestAppContext| {
        let holds_the_time = |node: &Node| {
            let time = Some("chat-message-m1-time");
            let holds = node.children().iter().any(|child| child.key() == time);
            node.style().filter(|_| holds)
        };
        let at = first(cx.root(), &holds_the_time).expect("the time stands in a line");
        cx.styles()[at].min_size.height
    };
    assert_eq!(line(&cx), None);
    super::debug::debug(&mut cx, true);
    assert!(!stands(&cx, "m1", "own"), "no words, so no box");
    assert!(!stands(&cx, "m1", "height"), "no block yet");
    let tall = view::design::POINTER.hit.0 + crate::ui::full::UNDER_ASIDE.0;
    assert_eq!(line(&cx), Some(view::Rems(tall).into()));
}

#[test]
fn a_post_not_sent_says_so_under_its_box_and_takes_no_width_from_its_words() {
    let works = Works::default();
    let (mut cx, view) = at_a_desk(true, Talk::new(), |cx| {
        works.serve(cx);
        cx.host()
            .handle::<Submit<conversations::Conversations>>(|_| {
                Err(view::host::Error::new(
                    view::methods::refusal::SESSION_LOCKED,
                    "Unlock the key",
                ))
            });
    });
    let draft = format!("draft-{}", Address::of(a_page()).place_key());
    cx.simulate_input(&format!("{draft}/editor"), "on its way");
    cx.simulate_click(&format!("{draft}/send"));
    cx.run_until_parked();
    let named = waiting_id(&view);
    let post = cx.find(&format!("chat-message-{named}-contents"));
    let post = post.expect("the post stands where it was written");
    let says_so = |part: &Node| holds(part, &format!("delivery-{named}-retry"));
    let (under, words) = post.children().split_last().expect("words and a line");
    assert!(says_so(under), "under the box");
    assert!(!words.is_empty());
    assert!(!words.iter().any(says_so), "not beside the words");
}

#[test]
fn on_a_desktop_the_line_stands_over_a_field_that_takes_no_words_and_in_a_room_of_none() {
    for (posting, rows) in [
        (conversations::Posting::Closed, vec![row(1, 8, "hello")]),
        (conversations::Posting::Anyone, Vec::new()),
    ] {
        let works = at_work();
        let talk = Talk::new();
        talk.rows.replace(rows);
        talk.access.replace(Some(Access {
            posting,
            ..Access::OPEN
        }));
        let (mut cx, _view) = at_a_desk(true, talk, |cx| works.serve(cx));
        assert_eq!(says(&cx, IN_THE_ROOM), ["ada", "searching code"]);
        let texts = cx.texts();
        let said = texts.iter().filter(|text| text.contains("searching code"));
        assert_eq!(said.count(), 1, "said once: {texts:?}");
        assert!(cx.interactivity("chat-room-foot").block_mouse_except_scroll);
        let running = working_view::mark_key(&work(52, ActivityState::Tools).work());
        let opened = pressed(&mut cx, &format!("chat-working-{running}"));
        assert_eq!(opened.len(), 1, "{opened:?}");
    }
}

fn in_the_column(cx: &TestAppContext, node: &Node, key: &str) -> bool {
    let narrowest = node.style().and_then(|id| cx.styles()[id].max_size.width);
    let is_column = narrowest == Some(crate::ui::full::COLUMN.into());
    let within = |part: &Node| in_the_column(cx, part, key);
    holds(node, key) && (is_column || node.children().iter().any(within))
}

#[test]
fn on_a_desktop_the_field_leaves_the_room_the_bar_beside_the_rows_takes() {
    let (cx, _view) = at_a_desk(true, Talk::new(), |_| {});
    let kept = cx.style("chat-room-composer").margin.right;
    assert_eq!(kept, Some(design::bar_room(false).into()));
}

#[test]
fn on_a_desktop_what_stands_between_the_list_and_the_field_stands_in_their_column() {
    for full_width in [true, false] {
        let works = Works::default();
        let (mut cx, view) = at_a_desk(full_width, Talk::new(), |cx| works.serve(cx));
        cx.update(&view, |chat, _, cx| {
            chat.copy = Some(crate::state::CopyRange {
                pane: Pane::Timeline,
                anchor: 1,
                head: Some(1),
            });
            cx.notify();
        });
        cx.run_until_parked();
        let stands = |cx: &TestAppContext, key: &str| {
            assert!(cx.find(key).is_some(), "{key}");
            in_the_column(cx, cx.root(), key)
        };
        assert_eq!(stands(&cx, "chat-room-compose"), full_width);
        assert_eq!(stands(&cx, "chat-selection-bar"), full_width);
        cx.update(&view, |chat, window, cx| {
            chat.copy = None;
            chat.open_menu(
                Pane::Timeline,
                1,
                crate::Mode::Editing,
                crate::Spot::Keys,
                window,
                cx,
            );
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(stands(&cx, "chat-message-editing"), full_width);
    }
}

#[test]
fn on_a_desktop_the_pointer_is_a_hand_over_every_press_at_a_threads_foot_and_over_no_message() {
    let works = at_work();
    let thread = a_whole_page_thread(2);
    let (mut cx, _view) = drawn(true, thread, Talk::new(), |cx| works.serve(cx));
    cx.simulate_touch(false);
    cx.simulate_resize(1100., 780.);
    cx.run_until_parked();
    let draft = format!("draft-{}/2", Address::of(a_page()).place_key());
    cx.simulate_input(&format!("{draft}/editor"), "on its way");
    cx.run_until_parked();
    let running = working_view::mark_key(&work(52, ActivityState::Tools).work());
    let at_the_foot =
        ["attach", "voice", "send", "to-channel"].map(|name| format!("{draft}/{name}"));
    let at_the_foot = at_the_foot
        .into_iter()
        .chain([format!("chat-working-{running}")]);
    for key in at_the_foot {
        let over = cx.style(&key).mouse_cursor;
        assert_eq!(over, Some(view::CursorStyle::PointingHand), "{key}");
    }
    let over = cx.style("chat-message-m2").mouse_cursor;
    assert_eq!(over, Some(view::CursorStyle::Arrow));
}
