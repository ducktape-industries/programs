//! The embed contract: what the frame is handed (`host.framing`), what it tells its embedder
//! (`host.frame_tell`) and the thread it asks it to open (`host.frame_ask`).
use super::*;
use conversations::frame::{
    Given, LANDED, Landed, NamedRoom, NamedRooms, Piece, ROOMS, ROOMS_OFFERED, ROWS, Row, Rows,
    RowsAsk, SEALED_OPEN, SHOWN, SealedOpen, SealedOpened, Shown, THREAD_FOLLOWED, THREAD_OPEN,
    ThreadFollowed, ThreadOpen, ThreadOpened, ToWrite,
};
use view::methods::{FrameAsk, FrameAsking, FrameLayout, FrameTell, Framing, FramingGiven};

mod appeared;

fn appeared(cx: &mut TestAppContext, seq: u64) {
    cx.simulate_bounds(&format!("chat-shown-m{seq}"), (0., 0.), (100., 20.));
    cx.run_until_parked();
}

pub(super) fn told(cx: &mut TestAppContext) -> Rc<RefCell<Vec<FrameAsking>>> {
    let told = Rc::new(RefCell::new(Vec::new()));
    let heard = told.clone();
    cx.host().handle::<FrameTell>(move |asking| {
        heard.borrow_mut().push(asking);
        Ok(())
    });
    told
}

pub(super) fn framed(cx: &mut TestAppContext, entry: Option<u64>, hears: bool) {
    let given = borsh::to_vec(&Given {
        entry,
        ..Given::default()
    })
    .expect("a given encodes");
    cx.host().stream::<FramingGiven>().send(Framing {
        given,
        hears,
        ..Framing::default()
    });
    cx.run_until_parked();
}

pub(super) fn framed_whole(cx: &mut TestAppContext) {
    let given = borsh::to_vec(&Given {
        whole: true,
        ..Given::default()
    })
    .expect("a given encodes");
    cx.host().stream::<FramingGiven>().send(Framing {
        given,
        hears: true,
        ..Framing::default()
    });
    cx.run_until_parked();
}

fn one_reply_under_2() -> Talk {
    let talk = Talk::new();
    talk.replies.borrow_mut().push(MsgRow {
        thread: Some(2),
        ..row(4, 8, "the one reply")
    });
    talk
}

#[test]
fn a_place_read_whole_tells_each_loaded_roots_last_reply_read_at_its_foot() {
    let mut told_to = None;
    let (mut cx, _view, _) = open_on(one_reply_under_2(), |cx| told_to = Some(told(cx)));
    let told = told_to.expect("the frame's tell is answered");
    framed(&mut cx, None, true);
    appeared(&mut cx, 3);
    let apart = told
        .borrow()
        .last()
        .map(shown)
        .expect("the frame told what it shows");
    assert_eq!(apart.threads, Vec::new(), "a folded thread stays unread");
    framed_whole(&mut cx);
    appeared(&mut cx, 3);
    let whole = told
        .borrow()
        .last()
        .map(shown)
        .expect("the frame told what it shows");
    assert_eq!(whole.threads, vec![(2, 4)]);
}

#[test]
fn a_thread_opened_alone_marks_each_new_day_even_at_the_same_hour() {
    use super::linked::{NOW, says};
    use view::methods::{ChainHeads, Head};

    const DAY: u64 = 86_400_000;
    for (full_width, touch) in [(false, false), (false, true), (true, false), (true, true)] {
        let room = super::arriving::general();
        let talk = Talk::new();
        talk.rows.replace(vec![MsgRow {
            root_key: room.root_key(),
            time: NOW - 2 * DAY,
            ..row(2, 8, "Who owns onboarding?")
        }]);
        let reply = |seq, author, time, text| MsgRow {
            root_key: room.root_key(),
            thread: Some(2),
            time,
            ..row(seq, author, text)
        };
        talk.replies.replace(vec![
            reply(3, 7, NOW - 2 * DAY, "I do"),
            reply(4, 8, NOW - DAY, "Any news?"),
            reply(5, 7, NOW - DAY, "Nearly there"),
            reply(6, 8, NOW, "It is live"),
        ]);
        let (mut cx, _view, _) = open_on(talk, |_| {});
        let _ = told(&mut cx);
        let asked = thread_opened_by(&mut cx, ThreadOpened::Opened);
        cx.simulate_touch(touch);
        if touch {
            cx.simulate_resize(390., 844.);
        }
        cx.host().stream::<ChainHeads>().send(Head {
            time: NOW,
            ..Head::default()
        });
        let given = Given {
            full_width,
            ..Given::default()
        };
        let route = conversations::link::path(&room, None).join("/");
        cx.host().stream::<HostRoute>().send(route);
        cx.host().stream::<FramingGiven>().send(Framing {
            given: conversations::frame::encode(&given),
            hears: true,
            ..Framing::default()
        });
        cx.run_until_parked();
        cx.simulate_click("chat-message-m2-replies");
        cx.run_until_parked();
        let open = &asked.borrow()[0];
        let thread = crate::place::in_thread(&open.at.place_key(), Some(open.root));
        let route = conversations::link::path(&thread, None).join("/");
        cx.host().stream::<HostRoute>().send(route);
        cx.run_until_parked();

        assert!(cx.has_text("It is live"));
        let days = [2, 3, 4, 5, 6].map(|seq| cx.find(&format!("chat-day-m{seq}")).is_some());
        assert_eq!(
            days,
            [true, false, true, false, true],
            "{full_width} {touch}"
        );
        assert_eq!(says(&cx, "chat-day-m4"), ["Yesterday"]);
        assert_eq!(says(&cx, "chat-day-m6"), ["Today"]);
        assert!(cx.find("chat-message-m4-parting").is_none());
        if touch {
            assert!(cx.find("chat-message-m2-reply-separator").is_some());
        }
    }
}

#[test]
fn a_frame_at_a_thread_draws_that_thread_alone_and_tells_its_replies_read() {
    let mut told_to = None;
    let (mut cx, view, _) = open_on(one_reply_under_2(), |cx| told_to = Some(told(cx)));
    let told = told_to.expect("the frame's tell is answered");
    let asked = thread_opened_by(&mut cx, ThreadOpened::Opened);
    framed(&mut cx, None, true);
    let thread = crate::place::in_thread(&place(), Some(2));
    let route = conversations::link::path(&thread, None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.alone(), Some(2)));
    assert!(
        asked.borrow().is_empty(),
        "the thread it names is not asked open"
    );
    assert!(cx.has_text("the one reply"), "{:?}", cx.texts());
    assert!(
        cx.has_text("hi there"),
        "the thread opens with its root: {:?}",
        cx.texts()
    );
    assert!(cx.find("chat-message-rows").is_none(), "no timeline");
    appeared(&mut cx, 4);
    let last = told
        .borrow()
        .last()
        .map(shown)
        .expect("the frame told what it shows");
    assert_eq!(last.read_to, None);
    assert_eq!(last.threads, vec![(2, 4)]);
}

#[test]
fn a_frame_of_one_thread_tells_while_its_reader_reads_each_reply_as_it_comes() {
    let mut told_to = None;
    let (mut cx, _view, _) = open_on(one_reply_under_2(), |cx| told_to = Some(told(cx)));
    let told = told_to.expect("the frame's tell is answered");
    let followed = || -> Vec<bool> {
        let asked = told.borrow();
        let told = asked.iter().filter(|asking| asking.kind == THREAD_FOLLOWED);
        told.map(|asking| {
            let told: ThreadFollowed =
                conversations::frame::decode(&asking.body).expect("it decodes");
            assert_eq!((told.at, told.root), (at(), 2));
            told.followed
        })
        .collect()
    };
    framed(&mut cx, None, true);
    assert!(followed().is_empty(), "a room follows no thread");
    let thread = crate::place::in_thread(&place(), Some(2));
    let route = conversations::link::path(&thread, None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    assert_eq!(followed(), [true], "it opens at its newest reply");
    super::threads::list_of_shows(&mut cx, "chat-thread-messages", 0..1);
    assert_eq!(followed(), [true, false], "its reader went up");
    super::threads::list_rests_at_its_end(&mut cx, "chat-thread-messages", 0..99);
    assert_eq!(followed(), [true, false, true]);
    cx.host().stream::<HostVisible>().send(false);
    cx.run_until_parked();
    assert_eq!(followed().last(), Some(&false), "nobody looks at it");
}

#[test]
fn a_thread_framed_alone_fills_its_frame_with_its_reply_field_at_the_foot() {
    let (mut cx, view, _) = open_on(one_reply_under_2(), |_| {});
    cx.simulate_resize(800., 600.);
    framed(&mut cx, None, true);
    cx.host().stream::<HostRoute>().send(a_whole_page_thread(2));
    cx.run_until_parked();
    let fit = view.read(|chat| chat.list_fit(Pane::Thread(2)));
    assert_eq!(fit, crate::threads_open::ListFit::Fill);
    let rows = list_in(cx.node("chat-thread-messages")).expect("the thread's list");
    assert!(
        matches!(
            rows,
            view::wire::Node::List {
                sizing: view::wire::ListSizingBehavior::Auto,
                ..
            }
        ),
        "the list takes the frame's height, not its rows'"
    );
    let style = &cx.styles()[rows.style().expect("the list's style")];
    assert_eq!(style.max_size.height, None, "and stops at no cap");
    assert!(cx.find("chat-thread-below-2-edge").is_none());
    view.read(|chat| {
        assert!(
            !chat.hangs(Pane::Thread(2)),
            "its replies are the frame's own messages, not comments hung below one"
        )
    });
    assert!(
        cx.find("chat-message-m2-line").is_none(),
        "and no line hangs them from a message above"
    );
}

#[test]
fn a_thread_framed_alone_is_still_alone_once_its_state_is_handed_to_new_code() {
    let (mut cx, view, _) = open_on(one_reply_under_2(), |_| {});
    framed(&mut cx, None, true);
    cx.host().stream::<HostRoute>().send(a_whole_page_thread(2));
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.alone(), Some(2)));
    let snapshot = cx.snapshot().expect("the view hands its state over");
    let restored = cx
        .restore::<Conversation>(&snapshot)
        .expect("new code takes the state");
    cx.run_until_parked();
    restored.read(|chat| {
        assert_eq!(
            chat.alone(),
            Some(2),
            "the route is handed out once, so the thread it named stays with the room"
        )
    });
    assert!(cx.find("chat-message-rows").is_none(), "no timeline");
}

fn shown(asking: &FrameAsking) -> Shown {
    assert_eq!(asking.kind, SHOWN);
    borsh::from_slice(&asking.body).expect("a shown decodes")
}

#[test]
fn a_frame_that_hears_is_told_what_is_on_screen_once_each_time_it_moves() {
    let mut told_to = None;
    let (mut cx, view, _) = opened_with(|cx| told_to = Some(told(cx)));
    let told = told_to.expect("the frame's tell is answered");
    framed(&mut cx, None, true);
    appeared(&mut cx, 3);
    let first = told
        .borrow()
        .last()
        .map(shown)
        .expect("the frame told what it shows");
    assert_eq!(first.at, at());
    assert_eq!(first.threads, Vec::new());
    let count = told.borrow().len();
    cx.update(&view, |_, _, cx| cx.notify());
    cx.run_until_parked();
    assert_eq!(
        told.borrow().len(),
        count,
        "a frame that moved nothing tells nothing"
    );
}

#[test]
fn a_frame_nobody_hears_tells_nothing() {
    let mut told_to = None;
    let (mut cx, _view, _) = opened_with(|cx| told_to = Some(told(cx)));
    let told = told_to.expect("the frame's tell is answered");
    framed(&mut cx, None, false);
    appeared(&mut cx, 3);
    assert!(told.borrow().is_empty());
}

#[test]
fn the_entry_the_embedder_hands_stands_the_unread_line_past_it() {
    let (mut cx, view, _) = opened();
    assert!(
        cx.find("chat-unread-marker").is_none(),
        "nothing handed, nothing unread"
    );
    framed(&mut cx, Some(1), false);
    view.read(|chat| assert_eq!(chat.reads.boundary, 1));
    assert!(
        chat_framed(&view),
        "a frame that is handed an entry is embedded"
    );
    assert!(cx.find("chat-unread-marker").is_some());
}

#[test]
fn the_unread_line_stands_over_what_another_wrote_and_never_over_the_readers_own() {
    let (mut cx, _view, talk) = opened();
    framed(&mut cx, Some(3), false);
    let line = |cx: &mut TestAppContext, came: MsgRow| {
        talk.rows.borrow_mut().push(came);
        moved(cx);
        cx.find("chat-unread-marker").is_some()
    };
    assert!(!line(&mut cx, row(4, 7, "the reader's own")));
    assert!(line(&mut cx, row(5, 8, "its answer")));
}

fn chat_framed(view: &Entity<Conversation>) -> bool {
    view.read(|chat| chat.framed)
}

pub(super) fn thread_opened_by(
    cx: &mut TestAppContext,
    opened: ThreadOpened,
) -> Rc<RefCell<Vec<ThreadOpen>>> {
    let asked = Rc::new(RefCell::new(Vec::new()));
    let heard = asked.clone();
    cx.host().handle::<FrameAsk>(move |asking| {
        assert_eq!(asking.kind, THREAD_OPEN);
        let open = borsh::from_slice(&asking.body).expect("a thread open decodes");
        heard.borrow_mut().push(open);
        Ok(borsh::to_vec(&opened).expect("an answer encodes"))
    });
    asked
}

pub(super) fn places_of(asked: &Rc<RefCell<Vec<ThreadOpen>>>) -> Vec<ThreadOpen> {
    let asked = asked.borrow().clone();
    let place = |open: ThreadOpen| ThreadOpen {
        root_row: Vec::new(),
        ..open
    };
    asked.into_iter().map(place).collect()
}

#[test]
fn a_hearing_embedder_is_asked_to_open_a_thread_and_one_it_opens_stays_shut_below() {
    for (opened, below) in [(ThreadOpened::Opened, false), (ThreadOpened::Below, true)] {
        let mut asked_by = None;
        let (mut cx, view, talk) = opened_with(|cx| asked_by = Some(thread_opened_by(cx, opened)));
        let asked = asked_by.expect("the frame's ask is answered");
        let _ = told(&mut cx);
        framed(&mut cx, None, true);
        cx.update(&view, |chat, _, cx| {
            cx.notify();
            chat.open_thread(InThread::under(2), cx);
        });
        cx.run_until_parked();
        let by_its_root = ThreadOpen {
            at: at(),
            root: 2,
            seq: None,
            landing: false,
            reply: false,
            root_row: Vec::new(),
            unasked: false,
        };
        assert_eq!(places_of(&asked), [by_its_root]);
        let handed = asked.borrow()[0].root_row.clone();
        let handed: crate::handed::Handed =
            conversations::frame::decode(&handed).expect("the message it is under");
        assert_eq!(Some(handed.row), talk.root(2));
        let shown = view.read(|chat| {
            chat.room
                .as_ref()
                .is_some_and(|room| room.threads.contains(2))
        });
        assert_eq!(shown, below, "{opened:?}");
    }
}

#[test]
fn a_frame_nobody_hears_opens_its_threads_below_unasked() {
    let (mut cx, view, _) = opened();
    cx.update(&view, |chat, _, cx| {
        cx.notify();
        chat.open_thread(InThread::under(2), cx);
    });
    cx.run_until_parked();
    view.read(|chat| {
        assert!(
            chat.room
                .as_ref()
                .is_some_and(|room| room.threads.contains(2))
        )
    });
}

#[test]
fn a_given_carrying_fields_this_view_does_not_know_still_stands_its_unread_line() {
    let (mut cx, view, _) = opened();
    let mut given = borsh::to_vec(&Given {
        entry: Some(1),
        ..Given::default()
    })
    .expect("a given encodes");
    given.extend([1, 2, 3]);
    cx.host().stream::<FramingGiven>().send(Framing {
        given,
        hears: false,
        ..Framing::default()
    });
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.reads.boundary, 1));
}

#[test]
fn a_frame_lands_on_the_message_its_link_names_and_a_link_conversations_refuses_opens_none() {
    let message = conversations::link::path(&at(), Some(2)).join("/");
    let unmarked = message.replacen('@', "", 1);
    let segments: Vec<&str> = unmarked.split('/').collect();
    let refused = conversations::link::of(&segments);
    assert!(refused.is_none(), "{unmarked} names no conversation");
    for (route, opens) in [(message, Some((place(), 2))), (unmarked, None)] {
        let mut cx = TestAppContext::new();
        configure(&mut cx, &Talk::new());
        let view = cx.open::<Conversation>();
        cx.run_until_parked();
        cx.host().stream::<HostSession>().send(session());
        cx.host().stream::<HostVisible>().send(true);
        framed(&mut cx, None, false);
        cx.host().stream::<HostRoute>().send(route.clone());
        cx.run_until_parked();
        view.read(|chat| {
            let open = chat
                .room
                .as_ref()
                .map(|room| (room.id.clone(), room.target));
            assert_eq!(open, opens, "{route}");
        });
        match opens {
            Some(_) => assert!(cx.has_text("hi there"), "{route}"),
            None => {
                assert!(cx.has_text(&words::NO_CONVERSATION), "{route}");
                let said = format!("This link opens nothing here: {route}");
                assert!(cx.has_text(&said), "{:?}", cx.texts());
            }
        }
    }
}

pub(super) fn rows_answered(cx: &mut TestAppContext, rows: Rows) -> Rc<RefCell<Vec<RowsAsk>>> {
    let asked = Rc::new(RefCell::new(Vec::new()));
    let heard = asked.clone();
    cx.host().handle::<FrameAsk>(move |asking| {
        assert_eq!(asking.kind, ROWS);
        let ask = borsh::from_slice(&asking.body).expect("a rows ask decodes");
        heard.borrow_mut().push(ask);
        Ok(borsh::to_vec(&rows).expect("rows encode"))
    });
    asked
}

#[test]
fn the_rooms_its_embedder_names_are_asked_once_a_revision_and_offered_after_hash() {
    let link = "duck://testnet-0a1b2c3d/chat/general";
    let named = NamedRooms {
        rooms: vec![NamedRoom {
            name: "general".into(),
            link: link.into(),
            group: Some("jobs".into()),
            offered: true,
        }],
    };
    let asks = Rc::new(RefCell::new(Vec::new()));
    let counted = asks.clone();
    let (mut cx, view, _) = opened_with(|cx| {
        cx.host().handle::<FrameAsk>(move |asking| {
            counted.borrow_mut().push(asking.kind);
            Ok(borsh::to_vec(&named).expect("rooms encode"))
        });
    });
    let given = |rooms| {
        let given = Given {
            rooms,
            ..Given::default()
        };
        let given = borsh::to_vec(&given).expect("a given encodes");
        Framing {
            given,
            hears: true,
            ..Framing::default()
        }
    };
    cx.host().stream::<FramingGiven>().send(given(1));
    cx.run_until_parked();
    cx.host().stream::<FramingGiven>().send(given(1));
    cx.run_until_parked();
    assert_eq!(*asks.borrow(), [ROOMS], "one revision is asked once");
    cx.host().stream::<FramingGiven>().send(given(2));
    cx.run_until_parked();
    assert_eq!(
        *asks.borrow(),
        [ROOMS, ROOMS],
        "a moved revision is asked again"
    );
    let renders = cx.renders();
    cx.host().stream::<FramingGiven>().send(given(2));
    cx.run_until_parked();
    assert_eq!(cx.renders(), renders, "the same framing draws nothing");
    let editor = format!("draft-{}/editor", place());
    cx.simulate_input(&editor, "#");
    cx.run_until_parked();
    let asked = [ROOMS, ROOMS, ROOMS_OFFERED];
    assert_eq!(
        *asks.borrow(),
        asked,
        "what `#` offers is asked as it opens"
    );
    let offered = view.read(|chat| chat.naming_choices('#', ""));
    let [room] = offered.as_slice() else {
        panic!("the one named room: {offered:?}");
    };
    assert_eq!(room.token, format!("[#general]({link})"));
    assert_eq!(room.group.as_deref(), Some("jobs"));
    cx.simulate_input(&editor, "#g");
    cx.run_until_parked();
    assert_eq!(*asks.borrow(), asked, "and not at each letter");
}

#[test]
fn a_sealed_row_its_embedder_could_not_open_is_asked_again_once_the_seal_moves() {
    let talk = Talk::new();
    talk.sealing.borrow_mut().push(at().resource);
    talk.rows.borrow_mut().push(MsgRow {
        blocks: vec![conversations::Block::paragraph(conversations::SEALED)],
        ..row(9, 8, "")
    });
    let asks = Rc::new(RefCell::new(Vec::new()));
    let heard = asks.clone();
    let (mut cx, view, _) = open_on(talk, |cx| {
        cx.host().handle::<FrameAsk>(move |asking| {
            assert_eq!(asking.kind, SEALED_OPEN);
            let open: SealedOpen = borsh::from_slice(&asking.body).expect("an open decodes");
            heard.borrow_mut().push(open.seqs.clone());
            let rows = open.seqs.iter().map(|seq| (*seq, None)).collect();
            let opened = SealedOpened {
                rows,
                files: Default::default(),
            };
            Ok(borsh::to_vec(&opened).expect("rows encode"))
        });
    });
    let given = |seal| {
        let given = Given {
            seal,
            ..Given::default()
        };
        let given = borsh::to_vec(&given).expect("a given encodes");
        Framing {
            given,
            hears: true,
            ..Framing::default()
        }
    };
    cx.host().stream::<FramingGiven>().send(given(1));
    cx.run_until_parked();
    cx.host().stream::<FramingGiven>().send(given(1));
    cx.run_until_parked();
    assert_eq!(
        asks.borrow().as_slice(),
        [vec![9]],
        "one seal revision asks once"
    );
    view.read(|chat| assert!(chat.sealed(&place())));
    cx.host().stream::<FramingGiven>().send(given(2));
    cx.run_until_parked();
    assert_eq!(
        asks.borrow().as_slice(),
        [vec![9], vec![9]],
        "the moved seal asks again for what it could not open"
    );
}

#[test]
fn a_sealed_conversation_that_started_again_says_so_above_the_first_message_since() {
    for touch in [false, true] {
        let talk = Talk::new();
        talk.restarts.borrow_mut().push(2);
        let (mut cx, _, _) = open_on(talk, |_| {});
        if touch {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 640.);
        }
        cx.run_until_parked();
        assert!(cx.find("chat-again-m3").is_some(), "{:?}", cx.texts());
        assert!(cx.find("chat-again-m2").is_none());
        assert!(cx.has_text(&words::STARTED_AGAIN), "{:?}", cx.texts());
        assert!(cx.has_text(&words::STARTED_AGAIN_CAPTION));
    }
}

#[test]
fn a_conversation_with_an_agent_says_from_where_on_it_is_encrypted_and_what_everyone_can_read() {
    for touch in [false, true] {
        let talk = Talk::new();
        talk.seals_alone.set(true);
        talk.sealed_since.set(Some(2));
        let (mut cx, _, _) = open_on(talk, |_| {});
        if touch {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 640.);
        }
        cx.run_until_parked();
        assert!(cx.find("chat-sealed-from-m3").is_some(), "{:?}", cx.texts());
        assert!(cx.find("chat-sealed-from-m2").is_none());
        assert!(cx.has_text(&words::SEALED_FROM_HERE), "{:?}", cx.texts());
        assert!(cx.has_text(&words::SEALED_FROM_HERE_CAPTION));
        let said = cx.texts().into_iter();
        let in_the_open = said.filter(|said| *said == words::EVERYONE_CAN_READ_THIS.to_owned());
        assert_eq!(in_the_open.count(), 1, "{:?}", cx.texts());
    }
}

pub(super) fn hosted_row(key: &str, time: u64) -> Row {
    Row {
        key: key.into(),
        time,
        actors: vec![21],
        pieces: vec![Piece::Text("merged".into())],
        details: vec![vec![Piece::Text("crates: passed".into())]],
        ..Row::default()
    }
}

#[test]
fn an_embedder_that_supplies_rows_has_them_placed_among_the_messages_and_unfolded() {
    let rows = Rows {
        items: vec![
            hosted_row("new", 4_000_000_000_000),
            Row {
                link: Some("https://example.org/1".into()),
                ..hosted_row("old", 0)
            },
        ],
        ..Rows::default()
    };
    let mut asked_by = None;
    let (mut cx, view, _) = opened_with(|cx| asked_by = Some(rows_answered(cx, rows)));
    let asked = asked_by.expect("the frame's ask is answered");
    let given = borsh::to_vec(&Given {
        rows: Some(1),
        ..Given::default()
    })
    .expect("a given encodes");
    cx.host().stream::<FramingGiven>().send(Framing {
        given,
        hears: false,
        ..Framing::default()
    });
    cx.run_until_parked();
    assert_eq!(asked.borrow().len(), 1, "one page answered whole");
    let screenful = cx.update(&view, |_, _, cx| crate::room::screenful(cx));
    assert_eq!(asked.borrow()[0].limit, screenful as u64);
    assert!(cx.find("hosted-new").is_some());
    assert!(cx.find("hosted-old").is_some());
    assert!(
        cx.style("hosted-new-0").min_size.width.is_some(),
        "a long text piece shrinks to the line and wraps"
    );
    let named = |cx: &TestAppContext, key: &str| {
        let label = cx.interactivity(key).aria.label.clone();
        label.map_or_else(String::new, |label| label.to_string())
    };
    let (row, fold) = (named(&cx, "hosted-old-open"), named(&cx, "hosted-new-fold"));
    assert!(
        row.contains("merged, "),
        "a row that opens says itself: {row}"
    );
    assert!(fold.starts_with("Details, "), "{fold}");
    assert!(fold.ends_with("merged"), "{fold}");
    let is_unfolded = |cx: &TestAppContext| cx.interactivity("hosted-new-fold").aria.expanded;
    assert_eq!(is_unfolded(&cx), Some(false));
    assert!(!cx.has_text("crates: passed"));
    cx.simulate_click("hosted-new-fold");
    cx.run_until_parked();
    assert_eq!(is_unfolded(&cx), Some(true));
    assert!(cx.has_text("crates: passed"));
    view.read(|chat| assert!(chat.is_row_open("new")));
}

#[test]
fn hosted_rows_stay_in_place_through_pending_sends() {
    for accepted in [true, false] {
        let talk = Talk::new();
        *talk.rows.borrow_mut() = match accepted {
            true => vec![MsgRow {
                time: 2,
                ..row(1, 8, "served")
            }],
            false => vec![],
        };
        let named = |key: &str, time| Row {
            pieces: vec![Piece::Text(key.into())],
            ..hosted_row(key, time)
        };
        let rows = Rows {
            items: vec![named("new", 3), named("old", 1)],
            ..Rows::default()
        };
        let mut shown = match accepted {
            true => vec!["old", "served", "new"],
            false => vec!["old", "new"],
        };
        let (mut cx, view, _) = open_on(talk, |cx| {
            rows_answered(cx, rows);
        });
        cx.host().stream::<FramingGiven>().send(Framing {
            given: borsh::to_vec(&Given {
                rows: Some(1),
                ..Given::default()
            })
            .unwrap(),
            ..Framing::default()
        });
        cx.run_until_parked();
        for id in ["first", "second"] {
            cx.update(&view, |chat, _, cx| {
                let target = crate::composer::Target::Post {
                    channel: place(),
                    thread: None,
                };
                let pending = MsgRow {
                    message_id: id.into(),
                    ..row(0, 7, id)
                };
                chat.hold(&target, pending, cx);
            });
            cx.run_until_parked();
            shown.push(id);
            let mut texts = cx.texts();
            texts.retain(|text| ["old", "served", "new", "first", "second"].contains(&&**text));
            assert_eq!(texts, shown);
        }
    }
}

#[test]
fn a_deleted_message_takes_no_row_of_its_embedder_with_it() {
    for deleted in [1, 2] {
        let talk = Talk::new();
        for (row, time) in talk.rows.borrow_mut().iter_mut().zip([10, 20, 30]) {
            row.time = time;
        }
        let rows = Rows {
            items: vec![hosted_row("after", 35), hosted_row("between", 15)],
            ..Rows::default()
        };
        let (mut cx, _view, talk) = open_on(talk, |cx| {
            rows_answered(cx, rows);
        });
        let given = Given {
            rows: Some(1),
            ..Given::default()
        };
        cx.host().stream::<FramingGiven>().send(Framing {
            given: borsh::to_vec(&given).unwrap(),
            ..Framing::default()
        });
        cx.run_until_parked();
        talk.rows.borrow_mut()[deleted].deleted = true;
        moved(&mut cx);
        let place = format!("chat-message-m{}-place", deleted + 1);
        assert!(
            cx.find(&place)
                .is_some_and(|place| place.children().len() == 1)
        );
        assert!(cx.find("hosted-between").is_some());
        assert!(cx.find("hosted-after").is_some());
    }
}

#[test]
fn a_place_shows_its_messages_with_the_rows_that_stand_between_them_or_once_none_are_to_come() {
    let last = Rows {
        items: vec![hosted_row("last", 4_000_000_000_000)],
        ..Rows::default()
    };
    let supplied = borsh::to_vec(&last).expect("rows encode");
    for (answer, brings_a_row) in [(supplied, true), (Vec::new(), false)] {
        let (mut cx, _view, _) = opened_with(|cx| {
            cx.host().never::<FrameAsk>();
        });
        let given = Given {
            rows: Some(1),
            ..Given::default()
        };
        cx.host().stream::<FramingGiven>().send(Framing {
            given: borsh::to_vec(&given).expect("a given encodes"),
            ..Framing::default()
        });
        cx.run_until_parked();
        assert!(cx.has_text("hi there"), "what is shown goes on standing");
        let next = conversations::link::path(&Address::of(a_page()), None).join("/");
        cx.host().stream::<HostRoute>().send(next);
        cx.run_until_parked();
        assert!(!cx.has_text("hi there"), "a row may stand among them");
        cx.host().handle::<FrameAsk>(move |_| Ok(answer.clone()));
        cx.host().answer_held::<FrameAsk>();
        cx.run_until_parked();
        assert!(cx.has_text("hi there"));
        assert_eq!(cx.find("hosted-last").is_some(), brings_a_row);
    }
}

#[test]
fn rows_left_unanswered_in_one_place_are_asked_for_in_the_next() {
    let (mut cx, _view, _) = opened();
    let asked = Rc::new(RefCell::new(0));
    let heard = asked.clone();
    cx.host().handle::<FrameAsk>(move |_| {
        *heard.borrow_mut() += 1;
        Ok(Vec::new())
    });
    let given = borsh::to_vec(&Given {
        rows: Some(1),
        ..Given::default()
    })
    .expect("a given encodes");
    cx.host().stream::<FramingGiven>().send(Framing {
        given,
        ..Framing::default()
    });
    cx.run_until_parked();
    assert_eq!(*asked.borrow(), 1, "the place waits until its rows move");
    let next = conversations::link::path(&Address::of(a_page()), None).join("/");
    cx.host().stream::<HostRoute>().send(next);
    cx.run_until_parked();
    assert_eq!(*asked.borrow(), 2);
}

#[test]
fn a_frame_handed_no_rows_asks_for_none() {
    let mut asked_by = None;
    let (mut cx, _view, _) = opened_with(|cx| asked_by = Some(rows_answered(cx, Rows::default())));
    framed(&mut cx, None, false);
    let asked = asked_by.expect("the frame's ask is answered");
    assert!(asked.borrow().is_empty());
}

pub(super) fn framed_as(cx: &mut TestAppContext, layout: FrameLayout) {
    let given = borsh::to_vec(&Given::default()).expect("a given encodes");
    cx.host().stream::<FramingGiven>().send(Framing {
        given,
        hears: false,
        layout,
    });
    cx.run_until_parked();
}

fn flowing(cx: &mut TestAppContext) {
    framed_as(cx, FrameLayout::Flow);
}

fn first_list(node: &view::wire::Node) -> Option<&view::wire::Node> {
    if matches!(node, view::wire::Node::List { .. }) {
        return Some(node);
    }
    node.children().iter().find_map(first_list)
}

fn timeline_sizing(cx: &TestAppContext) -> (view::wire::ListSizingBehavior, bool) {
    let list = first_list(cx.node("chat-timeline")).expect("the timeline's list");
    let view::wire::Node::List { sizing, .. } = list else {
        unreachable!("first_list finds a list");
    };
    let style = &cx.styles()[list.style().expect("the list's style")];
    (*sizing, style.max_size.height.is_some())
}

#[test]
fn a_frame_that_flows_in_its_page_sets_its_timeline_out_whole() {
    let (mut cx, view, _) = opened();
    flowing(&mut cx);
    assert!(
        view.read(|chat| chat.frame_layout == FrameLayout::Flow),
        "the host said the frame flows"
    );
    let (sizing, capped) = timeline_sizing(&cx);
    assert!(
        matches!(sizing, view::wire::ListSizingBehavior::Infer),
        "the timeline is as tall as its rows, never a viewport of its own"
    );
    assert!(!capped, "and nothing caps it: the page scrolls it");
}

#[test]
fn a_pane_frame_keeps_its_timeline_scrolling_in_the_box_it_fills() {
    let (mut cx, view, _) = opened();
    framed(&mut cx, None, false);
    assert_eq!(view.read(|chat| chat.frame_layout), FrameLayout::Fill);
    let (sizing, _) = timeline_sizing(&cx);
    assert!(matches!(sizing, view::wire::ListSizingBehavior::Auto));
}

#[test]
fn a_snapshot_before_close_restores_the_open_conversation() {
    let (mut cx, view, _) = opened();
    fitting(&mut cx);
    let mut old = view.read(|chat| serde_json::to_value(chat).unwrap());
    old.as_object_mut().unwrap().remove("closable");
    let restored = cx
        .restore::<Conversation>(&view::wire::encode(&old))
        .expect("new code takes the state");
    restored.read(|chat| {
        assert!(chat.framed);
        assert!(!chat.closable);
        assert_eq!(chat.room.as_ref().map(|room| &room.id), Some(&place()));
    });
}

#[test]
fn a_snapshot_with_thread_heights_by_another_name_restores_all_but_them() {
    let (mut cx, view, _) = opened();
    let mut old = view.read(|chat| serde_json::to_value(chat).unwrap());
    old["threads_open"] = serde_json::json!({ "dragged_to": { (place()): { "2": 0. } } });
    let restored = cx
        .restore::<Conversation>(&view::wire::encode(&old))
        .expect("new code takes the state");
    restored.read(|chat| {
        assert_eq!(chat.room.as_ref().map(|room| &room.id), Some(&place()));
        assert_eq!(chat.threads_open.dragged(&place(), 2), None);
    });
}

const BLOCK_BODY: (f32, f32) = (825., 440.);

fn framed_to_write(cx: &mut TestAppContext, layout: FrameLayout) {
    cx.host().stream::<FramingGiven>().send(Framing {
        given: conversations::frame::encode(&Given {
            close_only: true,
            compose: true,
            ..Given::default()
        }),
        hears: true,
        layout,
    });
    cx.run_until_parked();
}

fn holds_the_keyboard(cx: &TestAppContext) -> Option<String> {
    cx.focused()
        .and_then(view::wire::Node::key)
        .map(str::to_owned)
}

#[test]
fn a_frame_opened_to_write_hands_its_composer_the_keyboard_once() {
    let editor = format!("draft-{}/editor", place());
    let (mut cx, _view, _) = opened();
    close_only(&mut cx, FrameLayout::Fit);
    assert_ne!(
        holds_the_keyboard(&cx),
        Some(editor.clone()),
        "a frame opened to be read leaves the keyboard where it is"
    );
    framed_to_write(&mut cx, FrameLayout::Fit);
    assert_eq!(holds_the_keyboard(&cx), Some(editor));
    cx.simulate_focus("chat-frame-close");
    framed_to_write(&mut cx, FrameLayout::Fill);
    assert_eq!(
        holds_the_keyboard(&cx).as_deref(),
        Some("chat-frame-close"),
        "a frame laid out again asks for nothing new"
    );
}

#[test]
fn a_frame_opened_to_write_before_it_is_drawn_has_the_keyboard_as_it_is_drawn() {
    let (mut cx, _view, _) = opened_with(|cx| cx.simulate_drawn(false));
    framed_to_write(&mut cx, FrameLayout::Fill);
    assert_eq!(holds_the_keyboard(&cx), None);
    cx.simulate_drawn(true);
    let editor = format!("draft-{}/editor", place());
    assert_eq!(holds_the_keyboard(&cx), Some(editor));
}

#[test]
fn a_frame_opened_to_write_on_a_touch_screen_keeps_its_keyboard_down() {
    let editor = format!("draft-{}/editor", place());
    let (mut cx, _view, _) = opened();
    cx.simulate_touch(true);
    framed_to_write(&mut cx, FrameLayout::Fit);
    assert_ne!(holds_the_keyboard(&cx), Some(editor));
}

fn pressed_to_write(cx: &mut TestAppContext, press: u64, at: &Address, layout: FrameLayout) {
    cx.host().stream::<FramingGiven>().send(Framing {
        given: conversations::frame::encode(&Given {
            write: Some(ToWrite {
                press,
                at: at.clone(),
            }),
            ..Given::default()
        }),
        hears: true,
        layout,
    });
    cx.run_until_parked();
}

#[test]
fn each_press_to_write_gives_the_place_it_names_the_keyboard_once() {
    let (mut cx, _view, _) = open_on(one_reply_under_2(), |_| {});
    let page = Address::of(a_page()).place_key();
    let thread = crate::place::in_thread(&page, Some(2));
    let reply = format!("draft-{page}/2/editor");
    let has_the_reply = |cx: &TestAppContext| holds_the_keyboard(cx).as_ref() == Some(&reply);
    pressed_to_write(&mut cx, 1, &thread, FrameLayout::Fill);
    assert_eq!(
        holds_the_keyboard(&cx),
        None,
        "the frame shows another place yet"
    );
    cx.host().stream::<HostRoute>().send(a_whole_page_thread(2));
    cx.run_until_parked();
    assert!(has_the_reply(&cx));
    cx.simulate_focus("chat-thread-list");
    pressed_to_write(&mut cx, 1, &thread, FrameLayout::Fit);
    assert!(
        !has_the_reply(&cx),
        "a frame laid out again asks for nothing new"
    );
    pressed_to_write(&mut cx, 2, &thread, FrameLayout::Fit);
    assert!(has_the_reply(&cx), "the reader pressed again");
    cx.simulate_focus("chat-thread-list");
    let snapshot = cx.snapshot().expect("the view hands its state over");
    cx.restore::<Conversation>(&snapshot)
        .expect("new code takes the state");
    cx.host().stream::<HostSession>().send(session());
    pressed_to_write(&mut cx, 2, &thread, FrameLayout::Fit);
    assert!(!has_the_reply(&cx), "the code before it took that press");
    pressed_to_write(&mut cx, 3, &thread, FrameLayout::Fit);
    assert!(has_the_reply(&cx));
}

#[test]
fn a_finger_raises_the_keyboard_in_a_thread_it_pressed_to_reply_in_and_not_in_one_it_opened() {
    let page = Address::of(a_page()).place_key();
    let thread = crate::place::in_thread(&page, Some(2));
    let reply = format!("draft-{page}/2/editor");
    let (mut cx, _view, _) = open_on(one_reply_under_2(), |_| {});
    cx.simulate_touch(true);
    framed(&mut cx, None, true);
    cx.host().stream::<HostRoute>().send(a_whole_page_thread(2));
    cx.run_until_parked();
    assert_eq!(holds_the_keyboard(&cx), None, "opened to be read");
    pressed_to_write(&mut cx, 1, &thread, FrameLayout::Fill);
    assert_eq!(holds_the_keyboard(&cx), Some(reply));
}

#[test]
fn a_press_to_reply_beside_takes_the_keys_off_the_message_until_the_reply_has_them() {
    let by_its_menu = |cx: &mut TestAppContext| {
        cx.simulate_focus("chat-message-list");
        cx.simulate_key_down("chat-message-list", "shift-f10");
        cx.run_until_parked();
        cx.simulate_click("chat-menu-reply");
    };
    let beside_it = |cx: &mut TestAppContext| cx.simulate_click("chat-message-m3-thread");
    let by_key = |cx: &mut TestAppContext| {
        cx.simulate_focus("chat-message-list");
        cx.simulate_key_down("chat-message-list", "t");
    };
    let presses: [&dyn Fn(&mut TestAppContext); 3] = [&by_its_menu, &beside_it, &by_key];
    let answers = [ThreadOpened::Opened, ThreadOpened::Below];
    let rests = |cx: &TestAppContext| holds_the_keyboard(cx).as_deref() == Some(crate::ui::REST);
    for (press, answer) in presses
        .iter()
        .flat_map(|press| answers.map(|to| (press, to)))
    {
        let (mut cx, view) = super::threads::a_whole_page(Talk::new());
        cx.host().never::<FrameAsk>();
        framed(&mut cx, None, true);
        press(&mut cx);
        cx.run_until_parked();
        assert!(rests(&cx), "{:?}", holds_the_keyboard(&cx));
        cx.simulate_key_down(crate::ui::REST, "e");
        cx.run_until_parked();
        view.read(|chat| assert!(chat.menu.is_none(), "an e is no edit of the message"));
        let _ = thread_opened_by(&mut cx, answer);
        cx.host().answer_held::<FrameAsk>();
        cx.run_until_parked();
        if answer == ThreadOpened::Below {
            let editor = format!("draft-{}/3/editor", Address::of(a_page()).place_key());
            assert_eq!(holds_the_keyboard(&cx), Some(editor));
            assert!(cx.find(crate::ui::REST).is_none());
            continue;
        }
        assert!(rests(&cx), "until the embedder gives them to the thread");
        cx.simulate_focus("chat-message-list");
        cx.run_until_parked();
        assert!(cx.find(crate::ui::REST).is_none());
        cx.simulate_key_down("chat-message-list", "e");
        cx.run_until_parked();
        view.read(|chat| {
            let mode = chat.menu.as_ref().map(|menu| menu.mode);
            assert_eq!(mode, Some(crate::Mode::Editing));
        });
    }
}

#[test]
fn a_reader_who_cannot_write_keeps_the_keys_where_the_press_left_them() {
    for answer in [ThreadOpened::Opened, ThreadOpened::Below] {
        let (mut cx, view) = super::threads::a_whole_page(one_reply_under_2());
        let reader = Session {
            account: None,
            ..session()
        };
        cx.host().stream::<HostSession>().send(reader);
        cx.host().never::<FrameAsk>();
        framed(&mut cx, None, true);
        assert!(view.read(|chat| !chat.may_write()));
        cx.simulate_click("chat-message-m2-thread");
        cx.run_until_parked();
        let left = holds_the_keyboard(&cx);
        assert!(left.is_some());
        assert_ne!(left.as_deref(), Some(crate::ui::REST));
        let _ = thread_opened_by(&mut cx, answer);
        cx.host().answer_held::<FrameAsk>();
        cx.run_until_parked();
        assert_eq!(holds_the_keyboard(&cx), left);
    }
}

fn close_only(cx: &mut TestAppContext, layout: FrameLayout) {
    cx.host().stream::<FramingGiven>().send(Framing {
        given: conversations::frame::encode(&Given {
            close_only: true,
            ..Given::default()
        }),
        hears: true,
        layout,
    });
    cx.run_until_parked();
}

#[test]
fn only_the_input_and_not_the_list_shares_a_row_with_close() {
    fn has_box(node: &view::wire::Node) -> bool {
        node.key().is_some_and(|key| key.ends_with("/box")) || node.children().iter().any(has_box)
    }
    fn ends_in_close(node: &view::wire::Node) -> Option<&view::wire::Node> {
        let last = node.children().last()?.key();
        let is_the_row = last == Some("chat-frame-close");
        let within = || node.children().iter().find_map(ends_in_close);
        is_the_row.then_some(node).or_else(within)
    }
    let mut centered = div().items_center();
    for touch in [false, true] {
        for count in [0, 1, 4] {
            let talk = Talk::new();
            *talk.rows.borrow_mut() = (1..=count).map(|n| row(n, 8, "comment")).collect();
            let mut notices = None;
            let (mut cx, view, _) = open_on(talk, |cx| notices = Some(told(cx)));
            let notices = notices.unwrap();
            cx.simulate_touch(touch);
            framed(&mut cx, None, false);
            assert!(cx.find("chat-frame-close").is_none());
            for layout in [FrameLayout::Fit, FrameLayout::Fill] {
                close_only(&mut cx, layout);
                assert!(!view.read(|chat| chat.reads.hears));
                let row = ends_in_close(cx.root()).expect("a row that ends in its close button");
                let [input, button] = row.children() else {
                    panic!("only the field and its close button");
                };
                assert!(has_box(input));
                assert!(first_list(input).is_none());
                assert_eq!(button.key(), Some("chat-frame-close"));
                let drawn = &cx.styles()[row.style().expect("the row's look")];
                assert_eq!(drawn.align_items, centered.style().align_items);
                let action = cx.interactivity("chat-frame-close");
                assert_eq!(action.aria.label.as_deref(), Some("Close"));
                assert!(action.focusable);
                let button = cx.style("chat-frame-close");
                if touch {
                    assert_eq!(button.size.width, Some(view::design::TOUCH.hit.into()));
                    assert_eq!(button.size.height, Some(view::design::TOUCH.hit.into()));
                } else {
                    assert_eq!(
                        button.min_size.height,
                        Some(view::design::POINTER.hit.into())
                    );
                }
            }
            assert!(notices.borrow().is_empty());
            cx.simulate_click("chat-frame-close");
            cx.run_until_parked();
            let notices = notices.borrow();
            assert_eq!(notices.len(), 1);
            assert_eq!(notices[0].kind, conversations::frame::CLOSE);
            assert!(notices[0].body.is_empty());
            drop(notices);
            framed(&mut cx, None, true);
            assert!(view.read(|chat| chat.reads.hears));
            assert!(cx.find("chat-frame-close").is_none());
        }
    }
}

#[test]
fn a_close_listener_posts_and_does_not_own_threads() {
    use crate::composer::{Send, Target};
    let (mut cx, view, talk) = opened();
    let asked = thread_opened_by(&mut cx, ThreadOpened::Opened);
    close_only(&mut cx, FrameLayout::Fit);
    cx.update(&view, |chat, _, cx| {
        let target = Target::Post {
            channel: place(),
            thread: None,
        };
        let send = Send {
            body: "hello <@8>".into(),
            quote: None,
            to_channel: false,
            over: None,
        };
        cx.notify();
        chat.post_now(target, send, cx);
        chat.open_thread(InThread::under(2), cx);
    });
    cx.run_until_parked();
    assert!(asked.borrow().is_empty());
    assert!(view.read(|chat| chat.room.as_ref().unwrap().threads.contains(2)));
    assert!(
        talk.posted
            .borrow()
            .iter()
            .any(|op| matches!(op, conversations::Op::Post { .. }))
    );
}

#[test]
fn a_closed_conversation_keeps_its_frame_exit() {
    for touch in [false, true] {
        let talk = Talk::new();
        *talk.access.borrow_mut() = Some(Access {
            posting: conversations::Posting::Closed,
            ..Access::OPEN
        });
        let (mut cx, _, _) = open_on(talk, |_| {});
        cx.simulate_touch(touch);
        close_only(&mut cx, FrameLayout::Fit);
        assert!(cx.find("chat-frame-close").is_some());
    }
}

fn fitting(cx: &mut TestAppContext) {
    let given = borsh::to_vec(&Given::default()).expect("a given encodes");
    cx.host().stream::<FramingGiven>().send(Framing {
        given,
        hears: false,
        layout: FrameLayout::Fit,
    });
    cx.run_until_parked();
}

#[test]
fn a_fitting_frame_shrinks_its_timeline_above_the_composer() {
    let (mut cx, view, _) = opened();
    fitting(&mut cx);
    assert_eq!(view.read(|chat| chat.frame_layout), FrameLayout::Fit);
    let most_tall = |cx: &TestAppContext| {
        let root = &cx.styles()[cx.root().style().unwrap()];
        assert_eq!(root.size.height, None, "the root stands at what it holds");
        view::testing::drawn_px(cx.style("chat-frame-body").max_size.height)
    };
    cx.simulate_resize(BLOCK_BODY.0, BLOCK_BODY.1);
    cx.run_until_parked();
    assert_eq!(
        most_tall(&cx),
        Some(BLOCK_BODY.1),
        "and never past the body its host tells it"
    );
    cx.simulate_resize(BLOCK_BODY.0, 300.);
    cx.run_until_parked();
    assert_eq!(
        most_tall(&cx),
        Some(300.),
        "which it follows as its embedder moves it"
    );
    let (sizing, capped) = timeline_sizing(&cx);
    assert!(
        matches!(sizing, view::wire::ListSizingBehavior::Infer),
        "the timeline is as tall as its rows"
    );
    assert!(!capped, "the frame, not a number, holds it in");
    assert_shrinking_path(&cx);
    assert!(cx.find("chat-room-compose").is_some());
    let timeline = cx.style("chat-timeline");
    assert_eq!(
        (timeline.flex_grow, timeline.flex_shrink),
        (Some(0.), Some(1.)),
        "it grows no further than its rows and shrinks once the frame is full"
    );
    assert_eq!(
        cx.style("chat-room-composer").margin.top,
        None,
        "the composer comes after the list, never over it"
    );
}

#[test]
fn a_fitting_conversation_keeps_the_composer_in_the_box_before_the_host_reports_a_resize() {
    for count in [1, 30] {
        let talk = Talk::new();
        *talk.rows.borrow_mut() = (1..=count)
            .map(|seq| row(seq, 7 + seq % 2, "Who owns the quarterly review now?"))
            .collect();
        let (mut cx, _view, _) = open_on(talk, |_| {});
        cx.simulate_resize(760., 900.);
        let given = conversations::frame::encode(&Given {
            story: true,
            full_width: true,
            ..Given::default()
        });
        cx.host().stream::<FramingGiven>().send(Framing {
            given,
            hears: false,
            layout: FrameLayout::Fit,
        });
        cx.run_until_parked();
        for height in [512., 300.] {
            let drawn = view::testing::laid::laid_within(cx.root(), cx.styles(), (760., height));
            let field = drawn.place("chat-room-composer").unwrap();
            let list = drawn.place("chat-timeline").unwrap();
            assert_eq!(list.bottom, field.top);
            assert!(field.height() > 0.);
            if count == 1 {
                assert!(field.bottom < height);
            } else {
                assert_eq!(field.bottom, height);
            }
        }
    }
}

#[test]
fn a_fitting_block_conversation_shows_its_close() {
    let (mut cx, _view, _) = opened();
    cx.simulate_resize(BLOCK_BODY.0, BLOCK_BODY.1);
    close_only(&mut cx, FrameLayout::Fit);
    assert!(cx.find("chat-frame-close").is_some());
}

#[test]
fn a_fitting_block_conversation_longer_than_its_box_shows_its_close() {
    let talk = Talk::new();
    *talk.rows.borrow_mut() = (1..=30)
        .map(|seq| row(seq, 7 + seq % 2, "a comment on the block"))
        .collect();
    let (mut cx, _view, _) = open_on(talk, |_| {});
    cx.simulate_resize(BLOCK_BODY.0, BLOCK_BODY.1);
    close_only(&mut cx, FrameLayout::Fit);
    assert!(cx.find("chat-frame-close").is_some());
}

fn assert_shrinking_path(cx: &TestAppContext) {
    let mut node = cx.root();
    while !matches!(node, view::wire::Node::List { .. }) {
        node = node
            .children()
            .iter()
            .find(|child| first_list(child).is_some())
            .expect("the column holding the list");
        let style = &cx.styles()[node.style().unwrap()];
        assert_eq!(style.size.height, None, "{:?}", node.key());
        assert_eq!(view::testing::drawn_px(style.min_size.height), Some(0.));
    }
}

#[test]
fn a_frame_that_fits_on_a_phone_stands_at_what_it_holds_up_to_its_box() {
    let (mut cx, view, _) = opened();
    cx.simulate_touch(true);
    cx.simulate_resize(390., 640.);
    fitting(&mut cx);
    assert_eq!(view.read(|chat| chat.frame_layout), FrameLayout::Fit);
    let root = &cx.styles()[cx.root().style().unwrap()];
    assert_shrinking_path(&cx);
    assert!(cx.find("send").is_some());
    assert_eq!(root.size.height, None, "the root stands at what it holds");
    assert!(
        cx.find("chat").is_some(),
        "with the phone's conversation inside"
    );
}

#[test]
fn back_lets_go_of_a_message_held_on_a_phone_in_a_frame_that_fits_as_in_one_that_fills() {
    for layout in [FrameLayout::Fit, FrameLayout::Fill] {
        let (mut cx, _view, _) = opened();
        cx.host().stream::<FramingGiven>().send(Framing {
            given: conversations::frame::encode(&Given::default()),
            hears: true,
            layout,
        });
        cx.run_until_parked();
        super::lifted::held(&mut cx, "m3");
        super::lifted::laid(&mut cx);
        assert!(super::lifted::is_open(&cx), "{layout:?}");
        cx.simulate_back();
        cx.run_until_parked();
        assert!(!super::lifted::is_open(&cx), "{layout:?}");
        assert_eq!(
            cx.back_handler(),
            None,
            "{layout:?}: nothing is left over it"
        );
    }
}

#[test]
fn a_flowing_timeline_pages_older_from_a_control_and_a_pane_as_its_first_row_shows() {
    let (mut cx, view, _) = opened();
    flowing(&mut cx);
    cx.update(&view, |chat, _, cx| {
        if let Some(room) = chat.room.as_mut() {
            room.has_older = true;
        }
        cx.notify();
    });
    cx.run_until_parked();
    let first_row = view.read(|chat| crate::listing::first_row(chat, Pane::Timeline));
    assert!(
        cx.find("chat-show-older").is_some(),
        "a whole timeline offers its older messages"
    );
    assert!(
        cx.find(&first_row).is_none(),
        "and holds no sensor that would page every older message in as it is laid out"
    );
    framed(&mut cx, None, false);
    cx.update(&view, |chat, _, cx| {
        if let Some(room) = chat.room.as_mut() {
            room.has_older = true;
        }
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("chat-show-older").is_none());
    assert!(
        cx.find(&first_row).is_some(),
        "a pane pages older in as its first row comes into view"
    );
}

pub(super) fn timeline_commands(cx: &TestAppContext) -> Vec<view::wire::ListCommand> {
    let list = first_list(cx.node("chat-timeline")).expect("the timeline's list");
    let view::wire::Node::List { commands, .. } = list else {
        unreachable!("first_list finds a list");
    };
    commands.clone()
}

pub(super) fn asked_until_parked(cx: &mut TestAppContext) -> Vec<view::wire::ListCommand> {
    let mut asked = Vec::new();
    loop {
        let report = cx.tick(Vec::new());
        asked.extend(timeline_commands(cx));
        if !report.busy && report.requests == 0 {
            return asked;
        }
    }
}

#[test]
fn a_flowing_timeline_asks_its_page_to_reveal_the_readers_own_post_and_nothing_else() {
    let (mut cx, view, _) = opened();
    flowing(&mut cx);
    cx.update(&view, |chat, _, cx| {
        chat.drawn(crate::Pane::Timeline).borrow_mut().aim = Some(crate::Aim::End);
        cx.notify();
    });
    let to_end = view::wire::ListCommand::ScrollToEnd;
    assert!(
        !asked_until_parked(&mut cx).contains(&to_end),
        "the end a pane opens at asks nothing of the page"
    );
    cx.update(&view, |chat, _, cx| {
        let target = crate::composer::Target::Post {
            channel: place(),
            thread: None,
        };
        chat.drafts.entry(&target.key(), cx);
        cx.notify();
        let send = crate::composer::Send {
            body: "landed".into(),
            quote: None,
            to_channel: false,
            over: None,
        };
        chat.post_now(target, send, cx);
    });
    assert!(
        asked_until_parked(&mut cx).contains(&to_end),
        "the reader's own post asks to be revealed, which the host carries out in the page"
    );
}

#[test]
fn a_thread_below_its_message_leaves_its_root_to_the_row_above_it() {
    let (mut cx, view, _) = open_on(one_reply_under_2(), |_| {});
    cx.update(&view, |chat, _, cx| {
        cx.notify();
        chat.open_thread(InThread::under(2), cx);
    });
    cx.run_until_parked();
    assert!(cx.has_text("the one reply"), "{:?}", cx.texts());
    let roots_drawn = cx.texts().iter().filter(|text| *text == "hi there").count();
    assert_eq!(roots_drawn, 1, "the timeline draws the root once");
}

pub(super) fn landed_told(asking: &FrameAsking) -> Option<Landed> {
    let landed = asking.kind == LANDED;
    landed.then(|| borsh::from_slice(&asking.body).expect("a landed decodes"))
}

#[test]
fn a_landing_its_route_named_is_told_once_and_a_route_dropping_it_leaves_the_view_where_it_stands()
{
    let mut told_to = None;
    let (mut cx, view, _) = opened_with(|cx| told_to = Some(told(cx)));
    let told = told_to.expect("the frame's tell is answered");
    let landing = conversations::link::path(&at(), Some(2)).join("/");
    cx.host().stream::<HostRoute>().send(landing);
    cx.run_until_parked();
    let unheard = told.borrow().iter().filter_map(landed_told).count();
    assert_eq!(unheard, 0, "a frame nobody hears tells nothing");
    framed(&mut cx, None, true);
    let landed: Vec<Landed> = told.borrow().iter().filter_map(landed_told).collect();
    assert_eq!(landed, [Landed { at: at(), seq: 2 }]);
    let dropped = conversations::link::path(&at(), None).join("/");
    cx.host().stream::<HostRoute>().send(dropped);
    cx.run_until_parked();
    let shown = view.read(|chat| chat.room.as_ref().and_then(|room| room.focused));
    assert_eq!(
        shown,
        Some((Pane::Timeline, 2)),
        "the view stays on the message it landed on"
    );
    framed(&mut cx, None, true);
    let landed = told.borrow().iter().filter_map(landed_told).count();
    assert_eq!(landed, 1, "a landing is told once");
}

#[test]
fn a_close_listener_is_told_the_landing_its_route_named() {
    let mut told_to = None;
    let (mut cx, _view, _) = opened_with(|cx| told_to = Some(told(cx)));
    let told = told_to.expect("the frame's tell is answered");
    close_only(&mut cx, FrameLayout::Fit);
    let landing = conversations::link::path(&at(), Some(2)).join("/");
    cx.host().stream::<HostRoute>().send(landing);
    cx.run_until_parked();
    let landed: Vec<Landed> = told.borrow().iter().filter_map(landed_told).collect();
    assert_eq!(landed, [Landed { at: at(), seq: 2 }]);
}

#[test]
fn a_link_to_a_message_in_a_thread_asks_for_it_as_a_landing_and_tells_the_landing_only_then() {
    let (newest_root, root, reply) = (3, 2, 5);
    for (named, seq) in [(reply, Some(reply)), (root, None)] {
        for touch in [false, true] {
            let mut order = None;
            let talk = super::shared_replies::talk_with_roots(newest_root);
            let (mut cx, view, _) = open_on(talk, |cx| {
                let told = told(cx);
                let asked = thread_opened_by(cx, ThreadOpened::Opened);
                order = Some((told, asked));
            });
            cx.simulate_touch(touch);
            let (told, asked) = order.expect("the frame's tell and ask are answered");
            framed(&mut cx, None, true);
            let room = Address::of(a_page());
            let route = conversations::link::path(&room, Some(named)).join("/");
            cx.host().stream::<HostRoute>().send(route);
            cx.run_until_parked();
            let landing = ThreadOpen {
                at: room.clone(),
                root,
                seq,
                landing: true,
                reply: false,
                root_row: Vec::new(),
                unasked: false,
            };
            assert_eq!(places_of(&asked), [landing], "asked once, and by no press");
            let landed: Vec<Landed> = told.borrow().iter().filter_map(landed_told).collect();
            let of_the_room = Landed {
                at: room,
                seq: named,
            };
            assert_eq!(landed, [of_the_room]);
            let open_here = view.read(|chat| {
                let room = chat.room.as_ref().expect("the room is open");
                room.threads.contains(root)
            });
            assert!(!open_here, "the embedder opened it");
        }
    }
}

#[test]
fn a_landing_still_asking_for_its_thread_is_not_told_yet() {
    let mut told_to = None;
    let talk = super::shared_replies::talk_with_roots(3);
    let (mut cx, _view, _) = open_on(talk, |cx| {
        told_to = Some(told(cx));
        cx.host().never::<FrameAsk>();
    });
    let told = told_to.expect("the frame's tell is answered");
    framed(&mut cx, None, true);
    let route = conversations::link::path(&Address::of(a_page()), Some(5)).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    let landed = |told: &Rc<RefCell<Vec<FrameAsking>>>| {
        let told = told.borrow();
        told.iter().filter_map(landed_told).count()
    };
    assert_eq!(landed(&told), 0, "the thread may still open over the room");
    let opened = conversations::frame::encode(&ThreadOpened::Opened);
    cx.host()
        .handle::<FrameAsk>(move |_: FrameAsking| Ok(opened.clone()));
    cx.host().answer_held::<FrameAsk>();
    cx.run_until_parked();
    assert_eq!(landed(&told), 1);
}

#[test]
fn a_frame_at_a_thread_lands_on_each_reply_its_route_names_and_tells_it_of_that_thread() {
    let mut told_to = None;
    let (mut cx, view, _) = open_on(one_reply_under_2(), |cx| told_to = Some(told(cx)));
    let told = told_to.expect("the frame's tell is answered");
    framed(&mut cx, None, true);
    let thread = crate::place::in_thread(&Address::of(a_page()).place_key(), Some(2));
    let goes = |cx: &mut TestAppContext, seq: Option<u64>| {
        let route = conversations::link::path(&thread, seq).join("/");
        cx.host().stream::<HostRoute>().send(route);
        cx.run_until_parked();
        view.read(|chat| chat.thread(2).map(|thread| thread.target))
    };
    let on_the_reply = Landed {
        at: thread.clone(),
        seq: 4,
    };
    assert_eq!(goes(&mut cx, None), Some(0));
    assert_eq!(told.borrow().iter().filter_map(landed_told).count(), 0);
    for landings in [1, 2] {
        assert_eq!(goes(&mut cx, Some(4)), Some(4));
        let landed: Vec<Landed> = told.borrow().iter().filter_map(landed_told).collect();
        assert_eq!(landed, vec![on_the_reply.clone(); landings]);
        assert_eq!(
            goes(&mut cx, None),
            Some(4),
            "the thread's address alone leaves it on the reply it landed on"
        );
    }
}

#[test]
fn a_new_frame_at_the_rooms_address_alone_tells_no_landing_and_stands_where_it_stood() {
    let mut told_to = None;
    let (mut cx, view, _) = opened_with(|cx| told_to = Some(told(cx)));
    let told = told_to.expect("the frame's tell is answered");
    framed(&mut cx, None, true);
    let landed = told.borrow().iter().filter_map(landed_told).count();
    assert_eq!(landed, 0);
    let target = view.read(|chat| chat.room.as_ref().map(|room| room.target));
    assert_eq!(target, Some(0));
}

#[test]
fn rows_without_messages_stand_in_the_list_until_a_message_takes_them() {
    let (mut cx, view, _) = opened();
    cx.update(&view, |chat, _, cx| {
        let room = chat.room.as_mut().unwrap();
        room.messages = view::Loadable::Ready(Vec::new().into());
        chat.hosted.rows = vec![Rc::new(hosted_row("step", 0))];
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("chat-message-rows").is_some(), "the list is drawn");
    assert!(cx.find("hosted-step").is_some());
    cx.update(&view, |chat, _, cx| {
        let room = chat.room.as_mut().unwrap();
        room.pending.push(row(1, 8, "pending"));
        room.settle();
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.has_text("pending"));
    assert!(cx.find("hosted-step").is_some());
}

fn entered_where_the_reader_stood_on_a_message_off_its_first_page(
    latest: bool,
) -> (TestAppContext, Entity<Conversation>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx, &Talk::new());
    let stood = view::scroll::Anchor {
        id: "gone".into(),
        seq: 1,
        offset: 0.,
    };
    cx.host().handle::<view::methods::StoreGet>(move |key| {
        Ok(key
            .starts_with("scroll/")
            .then(|| view::methods::encode(&stood)))
    });
    let view = cx.open::<Conversation>();
    cx.run_until_parked();
    cx.host().stream::<HostSession>().send(session());
    cx.host().stream::<HostVisible>().send(true);
    let given = borsh::to_vec(&Given {
        latest,
        ..Given::default()
    })
    .expect("a given encodes");
    cx.host().stream::<FramingGiven>().send(Framing {
        given,
        hears: true,
        ..Framing::default()
    });
    cx.host().stream::<HostRoute>().send(route());
    cx.run_until_parked();
    (cx, view)
}

#[test]
fn a_frame_given_latest_opens_at_its_newest_message_wherever_the_reader_stood() {
    let (_cx, view) = entered_where_the_reader_stood_on_a_message_off_its_first_page(false);
    let stands = view.read(|chat| chat.room.as_ref().map(|room| (room.landed, room.target)));
    assert_eq!(
        stands,
        Some((true, 1)),
        "a frame not given latest stands where the reader stood"
    );
    let (_cx, view) = entered_where_the_reader_stood_on_a_message_off_its_first_page(true);
    let opens = view.read(|chat| {
        let room = chat.room.as_ref().expect("the room is entered");
        (
            room.landed,
            room.target,
            chat.latest_offered(crate::Pane::Timeline),
        )
    });
    assert_eq!(
        opens,
        (false, 0, false),
        "a frame given latest opens at its newest message with nothing to jump to"
    );
}

fn stands_at_what_it_holds(cx: &TestAppContext) -> bool {
    let root = &cx.styles()[cx.root().style().expect("the root is styled")];
    root.size.height.is_none()
}

#[test]
fn a_frame_takes_no_room_until_its_view_knows_its_room_or_how_it_is_framed() {
    let talk = Talk::new();
    let mut cx = TestAppContext::new();
    configure(&mut cx, &talk);
    let view = cx.open::<Conversation>();
    cx.run_until_parked();
    view.read(|chat| assert!(chat.framing.is_none() && chat.room.is_none()));
    assert!(
        stands_at_what_it_holds(&cx),
        "a view that fills its frame stands it at its most, with nothing in it"
    );
    framed(&mut cx, None, false);
    assert!(
        !stands_at_what_it_holds(&cx),
        "told that it has a box of its own, it fills it"
    );
}

#[test]
fn a_frame_its_host_says_nothing_of_is_filled() {
    let talk = Talk::new();
    let mut cx = TestAppContext::new();
    configure(&mut cx, &talk);
    let _view = cx.open::<Conversation>();
    cx.run_until_parked();
    cx.host()
        .stream::<FramingGiven>()
        .refuse("unsupported", "an older host");
    cx.run_until_parked();
    assert!(!stands_at_what_it_holds(&cx));
}

#[test]
fn a_fitting_frame_whose_messages_are_read_holds_its_composer_alone() {
    let shapes = |layout| {
        let talk = Talk::new();
        let mut cx = TestAppContext::new();
        configure(&mut cx, &talk);
        cx.host().never::<Ask<::conversations::Conversations>>();
        let _view = cx.open::<Conversation>();
        cx.host().stream::<HostSession>().send(session());
        cx.host().stream::<HostVisible>().send(true);
        cx.host().stream::<HostRoute>().send(route());
        framed_to_write(&mut cx, layout);
        assert!(cx.find("chat-room-compose").is_some());
        let loading = cx.node("chat-messages-loading");
        assert_eq!(
            cx.has_text(&words::LOADING_MESSAGES),
            layout == FrameLayout::Fill
        );
        match loading.children() {
            [_, rows] => rows.children()[0].children().len(),
            [shapes] => shapes.children().len(),
            _ => panic!("the shapes stand in one box"),
        }
    };
    assert_eq!(shapes(FrameLayout::Fill), view::design::placeholder::PAGE);
    assert_eq!(
        shapes(FrameLayout::Fit),
        0,
        "the composer stands where it stays when nothing was said"
    );
}
