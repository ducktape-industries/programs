use super::super::threads::list_shows;
use super::*;
use view::methods::{FrameTell, PartRead, ReadPart, Spans, TellShown, Unseen, WatchReadParts};

fn with_replies() -> Talk {
    let talk = one_reply_under_2();
    talk.replies.borrow_mut().extend([
        MsgRow {
            thread: Some(1),
            ..row(5, 8, "another thread")
        },
        MsgRow {
            thread: Some(2),
            ..row(6, 8, "farther down")
        },
    ]);
    talk
}

fn threaded(cx: &mut TestAppContext) -> String {
    let path = conversations::link::path(&Address::of(a_page()), None).join("/");
    cx.host().stream::<HostRoute>().send(path.clone());
    cx.run_until_parked();
    path
}

#[test]
fn messages_wait_for_their_own_appearance_and_only_advance_their_part() {
    for phone in [false, true] {
        let (mut cx, view, _) = open_on(with_replies(), |_| {});
        cx.simulate_touch(phone);
        let path = threaded(&mut cx);
        assert!(cx.host().requests::<TellShown>().is_empty());
        appeared(&mut cx, 3);
        let reports = cx.host().requests::<TellShown>();
        assert_eq!(reports.len(), 1);
        assert_eq!(reports[0].read_to, 3);
        assert!(reports[0].threads.is_empty());
        let above = Unseen {
            timeline: Spans::of(1, 2),
            ..Unseen::default()
        };
        assert_eq!(reports[0].unseen, above, "nobody looked at the rows above");
        assert!(cx.find("chat-shown-m3").is_none());
        cx.update(&view, |chat, _, cx| {
            chat.toggle_thread(InThread::under(2), cx)
        });
        cx.run_until_parked();
        assert_eq!(cx.host().requests::<TellShown>().len(), 1);
        appeared(&mut cx, 4);
        let reports = cx.host().requests::<TellShown>();
        let seen = reports.last().unwrap();
        assert_eq!(seen.threads, [(2, 4)]);
        assert!(
            seen.unseen.is_empty(),
            "none stands before it in its thread"
        );
        assert_eq!(seen.read_to, 0);
        assert_eq!(seen.since, 0);
        assert_eq!(seen.conversation, path);
        cx.host().stream::<HostVisible>().send(false);
        cx.run_until_parked();
        assert!(cx.find("chat-shown-m6").is_none());
        cx.host().stream::<HostVisible>().send(true);
        cx.run_until_parked();
        appeared(&mut cx, 6);
        let reports = cx.host().requests::<TellShown>();
        let seen = reports.last().unwrap();
        assert_eq!(seen.threads, [(2, 6)]);
        let told_before_it_was_hidden = [(2, Spans::of(3, 4))];
        assert_eq!(
            seen.unseen.threads, told_before_it_was_hidden,
            "and the message between the two is another thread's"
        );
    }
}

#[test]
fn a_reader_who_goes_back_up_says_so_of_each_row_while_a_notice_of_one_is_unread() {
    for phone in [false, true] {
        let (mut cx, _view, _) = open_on(with_replies(), |cx| {
            let _ = cx.host().stream::<WatchReadParts>();
        });
        cx.simulate_touch(phone);
        threaded(&mut cx);
        beside_the_thread(&mut cx, None);
        appeared(&mut cx, 3);
        let told = |cx: &TestAppContext| {
            let embedder = cx.host().requests::<FrameTell>();
            let reports = cx.host().requests::<TellShown>();
            (reports.len(), embedder.len())
        };
        let (at_the_foot, embedder_told) = told(&cx);
        let unread = |cx: &mut TestAppContext, unseen_notices| {
            let timeline = PartRead {
                read_to: Some(3),
                unseen_notices,
                ..PartRead::default()
            };
            let parts = cx.host().stream::<WatchReadParts>();
            parts.send(vec![timeline, PartRead::default(), PartRead::default()]);
            cx.run_until_parked();
        };
        unread(&mut cx, 0);
        assert!(cx.find("chat-shown-m1").is_none(), "no notice waits for it");
        unread(&mut cx, 1);
        assert!(cx.find("chat-shown-m3").is_none(), "it was seen");
        appeared(&mut cx, 1);
        let report = cx.host().requests::<TellShown>().pop().unwrap();
        assert_eq!(report.read_to, 3);
        assert_eq!(report.unseen.timeline, Spans::of(2, 2));
        let both = (at_the_foot + 1, embedder_told);
        assert_eq!(told(&cx), both, "how far the room is read did not move");
        assert!(cx.find("chat-shown-m2").is_some());
        assert!(cx.find("chat-shown-m1").is_none());
    }
}

#[test]
fn each_reply_button_follows_only_its_own_position_not_an_older_display_origin() {
    for phone in [false, true] {
        let (mut cx, _view, _) = open_on(with_replies(), |cx| {
            let _ = cx.host().stream::<WatchReadParts>();
        });
        cx.simulate_touch(phone);
        let conversation = threaded(&mut cx);
        let expected = [None, Some(1), Some(2)].map(|thread| ReadPart {
            conversation: conversation.clone(),
            thread,
        });
        let requests = cx.host().requests::<WatchReadParts>();
        assert_eq!(requests.last().unwrap(), &expected);
        let parts = cx.host().stream::<WatchReadParts>();
        let dots = |cx: &TestAppContext| {
            [1, 2].map(|root| cx.find(&format!("chat-unread-replies-{root}")).is_some())
        };
        assert_eq!(dots(&cx), [false, false]);
        let old = PartRead {
            display_after: Some(5),
            ..PartRead::default()
        };
        let timeline = PartRead::default();
        parts.send(vec![timeline.clone(), old.clone(), old.clone()]);
        cx.run_until_parked();
        assert_eq!(dots(&cx), [false, true]);
        let read = PartRead {
            read_to: Some(6),
            ..old.clone()
        };
        let pending = PartRead {
            unread_notices: 1,
            ..old.clone()
        };
        parts.send(vec![timeline.clone(), pending, read.clone()]);
        cx.run_until_parked();
        assert_eq!(dots(&cx), [true, false]);
        parts.send(vec![timeline, old, read]);
        cx.run_until_parked();
        assert_eq!(dots(&cx), [false, false]);
        assert!(cx.host().requests::<TellShown>().is_empty());
    }
}

fn read_up_to<const PARTS: usize>(positions: [u64; PARTS]) -> Vec<PartRead> {
    let part = |read_to| PartRead {
        read_to: Some(read_to),
        ..PartRead::default()
    };
    positions.map(part).into()
}

fn way_down(cx: &TestAppContext, button: &str, says: &str) -> Option<String> {
    let texts = cx.texts();
    assert!(texts.iter().any(|text| text == says), "{says}: {texts:?}");
    let name = cx.interactivity(button).aria.label.as_ref();
    name.map(ToString::to_string)
}

#[test]
fn what_others_wrote_below_a_reader_further_up_is_counted_on_the_way_to_it() {
    let button = "chat-jump-latest-button";
    let latest = Some("Latest".to_owned());
    for phone in [false, true] {
        let (mut cx, view, talk) = open_on(with_replies(), |cx| {
            let _ = cx.host().stream::<WatchReadParts>();
        });
        cx.simulate_touch(phone);
        threaded(&mut cx);
        let parts = cx.host().stream::<WatchReadParts>();
        parts.send(read_up_to([3, 5, 6]));
        list_shows(&mut cx, 0..1);
        assert_eq!(way_down(&cx, button, "Latest"), latest, "all of it is read");
        let deleted = MsgRow {
            deleted: true,
            ..row(9, 8, "")
        };
        let written = [
            row(7, 8, "a fourth"),
            row(8, 7, "the reader's own, from their phone"),
            deleted,
            row(10, 8, "a fifth"),
        ];
        talk.rows.borrow_mut().extend(written);
        moved(&mut cx);
        let said = way_down(&cx, button, "2 new");
        assert_eq!(said.as_deref(), Some("Go to 2 new messages"));
        let stops_short = |cx: &mut TestAppContext, landed| {
            cx.update(&view, |chat, _, cx| {
                chat.room.as_mut().unwrap().landed = landed;
                cx.notify();
            });
            cx.run_until_parked();
        };
        stops_short(&mut cx, true);
        assert_eq!(way_down(&cx, button, "Latest"), latest, "more may be below");
        stops_short(&mut cx, false);
        parts.send(read_up_to([7, 5, 6]));
        cx.run_until_parked();
        let said = way_down(&cx, button, "1 new");
        assert_eq!(said.as_deref(), Some("Go to 1 new message"));
    }
}

fn reply(seq: u64) -> MsgRow {
    MsgRow {
        thread: Some(2),
        ..row(seq, 8, "said in its thread and to the room")
    }
}

/// A room of `rows`, replies among them, its reader at the oldest.
fn further_up(phone: bool, rows: Vec<MsgRow>) -> (TestAppContext, Talk) {
    let talk = Talk::new();
    *talk.rows.borrow_mut() = rows;
    let answering = talk.clone();
    let (mut cx, _, talk) = open_on(talk, |cx| {
        cx.host()
            .handle::<Ask<::conversations::Conversations>>(move |query| {
                Ok(match query {
                    conversations::Query::InTimelineAt { seqs, .. } => {
                        conversations::Reply::InTimeline(seqs)
                    }
                    query => answering.answer(query),
                })
            });
        let _ = cx.host().stream::<WatchReadParts>();
    });
    cx.simulate_touch(phone);
    threaded(&mut cx);
    list_shows(&mut cx, 0..1);
    (cx, talk)
}

fn reads_up_to<const PARTS: usize>(cx: &mut TestAppContext, positions: [u64; PARTS]) {
    let parts = cx.host().stream::<WatchReadParts>();
    parts.send(read_up_to(positions));
    cx.run_until_parked();
}

#[test]
fn a_reply_shown_to_the_room_is_new_where_it_stands_under_the_reader_and_is_not_read_in_its_thread()
{
    let button = "chat-jump-latest-button";
    for phone in [false, true] {
        let rows = vec![
            row(1, 7, "a root"),
            row(2, 7, "the root"),
            row(3, 8, "a root"),
            reply(4),
            row(5, 8, "a root"),
        ];
        let (mut cx, _) = further_up(phone, rows);
        reads_up_to(&mut cx, [5, 2]);
        way_down(&cx, button, "Latest");
        reads_up_to(&mut cx, [3, 2]);
        way_down(&cx, button, "2 new");
        reads_up_to(&mut cx, [3, 4]);
        way_down(&cx, button, "1 new");
    }
}

#[test]
fn a_reply_whose_root_is_not_held_is_counted_once_it_is_known_how_far_its_thread_is_read() {
    let button = "chat-jump-latest-button";
    for phone in [false, true] {
        let rows = (20..=23).map(|seq| row(seq, 8, "a root")).collect();
        let (mut cx, talk) = further_up(phone, rows);
        reads_up_to(&mut cx, [22]);
        way_down(&cx, button, "1 new");
        talk.rows.borrow_mut().push(reply(24));
        moved(&mut cx);
        way_down(&cx, button, "Latest");
        reads_up_to(&mut cx, [22, 5]);
        way_down(&cx, button, "2 new");
    }
}

#[test]
fn a_thread_counts_its_own_new_replies() {
    for phone in [false, true] {
        let (mut cx, view, _) = open_on(with_replies(), |cx| {
            let _ = cx.host().stream::<WatchReadParts>();
        });
        cx.simulate_touch(phone);
        threaded(&mut cx);
        cx.host()
            .stream::<WatchReadParts>()
            .send(read_up_to([1, 5, 4]));
        cx.update(&view, |chat, _, cx| {
            chat.toggle_thread(InThread::under(2), cx)
        });
        cx.run_until_parked();
        cx.update(&view, |chat, _, cx| {
            let room = chat.room.as_mut().unwrap();
            room.threads.get_mut(2).unwrap().scroll = crate::state::ThreadScroll::Reading;
            cx.notify();
        });
        cx.run_until_parked();
        let said = way_down(&cx, "chat-thread-jump-latest-button", "1 new");
        assert_eq!(said.as_deref(), Some("Go to 1 new message"));
    }
}

#[test]
fn the_readers_own_reply_lights_no_dot_beside_the_thread_it_stands_in() {
    for phone in [false, true] {
        let (mut cx, view, talk) = open_on(with_replies(), |cx| {
            let _ = cx.host().stream::<WatchReadParts>();
        });
        cx.simulate_touch(phone);
        threaded(&mut cx);
        cx.update(&view, |chat, _, cx| {
            chat.toggle_thread(InThread::under(2), cx)
        });
        cx.run_until_parked();
        let lights = |cx: &mut TestAppContext, seq: u64, author: u64| {
            talk.replies.borrow_mut().push(MsgRow {
                thread: Some(2),
                ..row(seq, author, "one more reply")
            });
            moved(cx);
            let not_marked_yet = PartRead {
                display_after: Some(6),
                ..PartRead::default()
            };
            let parts = cx.host().stream::<WatchReadParts>();
            let timeline = PartRead::default();
            parts.send(vec![timeline, not_marked_yet.clone(), not_marked_yet]);
            cx.run_until_parked();
            cx.find("chat-unread-replies-2").is_some()
        };
        assert!(!lights(&mut cx, 7, 7), "the reader's own");
        assert!(lights(&mut cx, 8, 8), "another's under it");
    }
}

fn beside_the_thread(cx: &mut TestAppContext, followed: Option<u64>) {
    let given = Given {
        followed_beside: followed,
        ..Given::default()
    };
    cx.host().stream::<FramingGiven>().send(Framing {
        given: conversations::frame::encode(&given),
        hears: true,
        ..Framing::default()
    });
    cx.run_until_parked();
}

#[test]
fn a_room_lights_no_dot_for_a_reply_its_reader_reads_in_the_frame_beside_it() {
    for phone in [false, true] {
        let (mut cx, _view, talk) = open_on(with_replies(), |cx| {
            let _ = cx.host().stream::<WatchReadParts>();
        });
        cx.simulate_touch(phone);
        threaded(&mut cx);
        beside_the_thread(&mut cx, Some(2));
        let dots = |cx: &TestAppContext| {
            [1, 2].map(|root| cx.find(&format!("chat-unread-replies-{root}")).is_some())
        };
        reads_up_to(&mut cx, [3, 4, 6]);
        assert_eq!(dots(&cx), [true, false]);
        for (seq, author) in [(7, 7), (8, 8)] {
            talk.replies.borrow_mut().push(MsgRow {
                thread: Some(2),
                ..row(seq, author, "said in the thread beside the room")
            });
            moved(&mut cx);
            assert_eq!(
                dots(&cx),
                [true, false],
                "by {author}, told read by nobody yet"
            );
        }
        beside_the_thread(&mut cx, None);
        assert_eq!(dots(&cx), [true, true], "its reader no longer follows it");
    }
}

#[test]
fn a_dot_stands_for_the_replies_below_the_readers_own_that_the_thread_does_not_hold() {
    let (mut cx, view, talk) = open_on(with_replies(), |cx| {
        let _ = cx.host().stream::<WatchReadParts>();
    });
    threaded(&mut cx);
    let page = cx.update(&view, |_, _, cx| crate::room::screenful(cx)) as u64;
    let (landing, last_held) = (7, 6 + page);
    let author = |seq| match seq == last_held {
        true => 7,
        false => 8,
    };
    let came = (landing..=last_held + 3).map(|seq| MsgRow {
        thread: Some(2),
        ..row(seq, author(seq), "one of many")
    });
    talk.replies.borrow_mut().extend(came);
    moved(&mut cx);
    let on_a_reply = InThread {
        root: 2,
        reply: Some(landing),
    };
    cx.update(&view, |chat, _, cx| chat.toggle_thread(on_a_reply, cx));
    cx.run_until_parked();
    let held = view.read(|chat| {
        let replies = chat.messages(crate::Pane::Thread(2));
        replies.last().map(|reply| reply.seq)
    });
    assert_eq!(held, Some(last_held));
    let before_them = PartRead {
        display_after: Some(6),
        ..PartRead::default()
    };
    let parts = cx.host().stream::<WatchReadParts>();
    parts.send(vec![PartRead::default(), before_them.clone(), before_them]);
    cx.run_until_parked();
    assert!(cx.find("chat-unread-replies-2").is_some());
}

#[test]
fn a_whole_room_needs_the_last_row_in_view_at_the_foot() {
    let (mut cx, view, _) = open_on(one_reply_under_2(), |_| {});
    framed_whole(&mut cx);
    let tail = |cx: &mut TestAppContext, at_tail| {
        cx.update(&view, |chat, _, cx| {
            chat.room.as_mut().unwrap().at_tail = at_tail;
            cx.notify();
        });
        cx.run_until_parked();
    };
    tail(&mut cx, false);
    appeared(&mut cx, 3);
    let reports = cx.host().requests::<TellShown>();
    assert_eq!(reports.len(), 1);
    assert!(reports[0].threads.is_empty());
    tail(&mut cx, true);
    assert_eq!(cx.host().requests::<TellShown>().len(), 1);
    appeared(&mut cx, 3);
    let report = cx.host().requests::<TellShown>().pop().unwrap();
    assert_eq!(report.threads, [(2, 4)]);
    let never_on_the_screen = [(2, Spans::of(3, 4))];
    assert_eq!(report.unseen.threads, never_on_the_screen);
}
