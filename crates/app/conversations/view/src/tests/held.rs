//! What the view holds of the open conversation is what the reader reaches from where they stand:
//! rows far from the reader go, a room followed at its tail holds a window off its head, and only
//! a thread the reader opened keeps rows.
use super::*;
use crate::questions::Tail;

fn room_of_rows(newest: u64) -> Room {
    let rows: Vec<MsgRow> = (1..=newest).map(|seq| row(seq, 7, "a row")).collect();
    Room {
        id: place(),
        at_tail: true,
        messages: Loadable::Ready(rows.into()),
        ..Room::default()
    }
}

fn chat_room() -> String {
    Address::of(conversations::Resource::new("chat", "room", "general")).place_key()
}

fn with_thread(room: &mut Room, root: u64, cx: &mut Context<Conversation>) {
    let thread = Thread {
        root,
        ..Thread::default()
    };
    room.threads.insert(thread, cx);
}

fn in_a_view(test: impl FnOnce(&mut Context<Conversation>)) {
    let (mut cx, view, _talk) = open_on(Talk::new(), |_| {});
    cx.update(&view, |_, _, cx| test(cx));
}

fn held(room: &Room) -> Vec<u64> {
    (room.messages.ready().into_iter().flatten())
        .map(|row| row.seq)
        .collect()
}

#[test]
fn rows_far_below_a_reader_who_read_up_go_and_the_room_reads_on_as_a_window_off_its_head() {
    let mut room = room_of_rows(100);
    let kept = room.held_past(20, 10, false);
    assert_eq!(kept, Some(30), "a screenful below the last row shown stays");
    room.keep_to(30);
    assert_eq!(held(&room), (1..=30).collect::<Vec<_>>());
    assert!(room.landed, "the rows below are read again at the foot");
    assert!(!room.at_tail);
}

#[test]
fn rows_within_two_screenfuls_below_stay() {
    let room = room_of_rows(100);
    assert_eq!(room.held_past(80, 10, false), None);
}

#[test]
fn notices_left_out_of_a_timeline_count_for_no_row_of_it() {
    let every_tenth_is_said = |seq: u64| match seq % 10 {
        0 => row(seq, 7, "some words"),
        _ => super::said_alone::notice(seq),
    };
    let among_notices: Vec<MsgRow> = (1..=300).map(every_tenth_is_said).collect();
    let mut room = Room {
        messages: Loadable::Ready(among_notices.into()),
        ..room_of_rows(0)
    };
    assert_eq!(room.held_past(100, 10, false), Some(110));
    assert_eq!(
        room.held_past(100, 10, true),
        None,
        "20 rows below, no more"
    );
    assert_eq!(room.held_past(90, 10, true), Some(190));
    assert!(!room.hold_from(210, 10, true), "20 rows above, no more");
    assert!(room.hold_from(220, 10, true));
    assert_eq!(
        held(&room).first(),
        Some(&120),
        "a screenful of words stays"
    );
}

#[test]
fn an_open_threads_root_is_held_once_whether_or_not_the_timeline_lists_it() {
    let reply = MsgRow {
        thread: Some(1),
        ..row(2, 8, "a reply")
    };
    let thread = Thread {
        root: 1,
        root_row: Some(row(1, 7, "a row")).into(),
        replies: Loadable::Ready(vec![reply].into()),
        ..Thread::default()
    };
    in_a_view(|cx| {
        let mut room = Room::default();
        room.threads.insert(thread, cx);
        let every_row =
            |room: &Room| -> Vec<u64> { room.held().rows().map(|row| row.seq).collect() };
        assert_eq!(every_row(&room), [1, 2]);
        room.messages = Loadable::Ready(vec![row(1, 7, "a row"), row(3, 7, "a row")].into());
        assert_eq!(every_row(&room), [1, 3, 2]);
    });
}

#[test]
fn an_open_threads_root_below_stays_with_every_row_above_it() {
    in_a_view(|cx| {
        let mut room = Room {
            id: chat_room(),
            ..room_of_rows(100)
        };
        with_thread(&mut room, 60, cx);
        assert_eq!(room.held_past(20, 10, false), Some(60));
    });
}

#[test]
fn a_comment_lists_replies_keep_no_row_and_leave_with_their_comment() {
    in_a_view(|cx| {
        let mut room = room_of_rows(100);
        with_thread(&mut room, 5, cx);
        with_thread(&mut room, 75, cx);
        assert_eq!(
            room.held_past(20, 10, false),
            Some(30),
            "replies under a comment keep no row below"
        );
        assert!(room.hold_from(80, 10, false), "nor any row above");
        assert!(
            !room.threads.contains(5),
            "a comment that left takes its replies with it"
        );
        assert!(room.threads.contains(75));
    });
}

#[test]
fn a_room_followed_at_its_tail_holds_a_window_however_much_lands() {
    let (mut cx, view, talk) = open_on(Talk::new(), |_| {});
    cx.simulate_resize(800., 440.);
    cx.run_until_parked();
    let page = cx.update(&view, |_, _, cx| crate::room::screenful(cx));
    cx.update(&view, |chat, _, cx| {
        chat.room.as_mut().expect("the room is open").at_tail = true;
        cx.notify();
    });
    let landed = (4..=400).map(|seq| row(seq, 7, &format!("comment {seq}")));
    talk.rows.borrow_mut().extend(landed);
    moved(&mut cx);
    view.read(|chat| {
        let room = chat.room.as_ref().expect("the room is open");
        let rows = held(room);
        assert_eq!(rows.last(), Some(&400), "the newest row is held");
        let window = 2 * page + 1;
        assert!(
            rows.len() <= window,
            "{} rows held, more than {window}",
            rows.len()
        );
    });
}

pub(super) fn cut_short(rows: impl Iterator<Item = MsgRow>) -> crate::queries::Page<MsgRow> {
    crate::queries::Page {
        root: None,
        rows: rows.collect(),
        next: Some(Vec::new()),
    }
}

fn a_thread_of(replies: u64) -> Talk {
    let talk = Talk::new();
    let under = (4..4 + replies).map(|seq| MsgRow {
        thread: Some(2),
        ..row(seq, 8, &format!("reply {seq}"))
    });
    talk.replies.borrow_mut().extend(under);
    talk
}

fn replies_held(view: &Entity<Conversation>) -> (Vec<u64>, bool) {
    view.read(|chat| {
        let thread = chat.thread(2).expect("the thread is open");
        let rows = thread.replies.ready().expect("its replies are read");
        let seqs = rows.iter().map(|row| row.seq).collect();
        (seqs, thread.has_older)
    })
}

#[test]
fn a_long_thread_opens_on_its_newest_replies_and_shows_older_ones_when_asked() {
    let (mut cx, view, talk) = open_on(a_thread_of(100), |_| {});
    let page = cx.update(&view, |chat, _, cx| {
        if chat.thread(2).is_none() {
            chat.toggle_thread(InThread::under(2), cx);
        }
        crate::room::screenful(cx) as u64
    });
    cx.run_until_parked();
    let newest_from = |from: u64| ((from..=103).collect::<Vec<_>>(), true);
    assert_eq!(replies_held(&view), newest_from(104 - page));
    cx.simulate_click("chat-thread-2-show-older");
    cx.run_until_parked();
    assert_eq!(replies_held(&view), newest_from(104 - 2 * page));
    talk.replies.borrow_mut().push(MsgRow {
        thread: Some(2),
        ..row(104, 8, "one more")
    });
    moved(&mut cx);
    let (held, has_older) = replies_held(&view);
    assert_eq!(held, (104 - 2 * page..=104).collect::<Vec<_>>());
    assert!(
        has_older,
        "a new reply is no word on the ones before those held"
    );
}

#[test]
fn a_thread_opened_on_an_old_reply_is_read_around_it() {
    let (mut cx, view, _) = open_on(a_thread_of(300), |_| {});
    cx.update(&view, |chat, _, cx| {
        if chat.thread(2).is_none() {
            chat.toggle_thread(InThread::under(2), cx);
        }
        let room = chat.room.as_mut().expect("the room is open");
        room.threads.get_mut(2).expect("its thread").target = 10;
        chat.retry_read(Pane::Thread(2), cx);
    });
    cx.run_until_parked();
    let (held, _) = replies_held(&view);
    assert!(held.contains(&9) & held.contains(&10) & held.contains(&11));
    assert!(!held.contains(&303), "the newest is not read for it");
    assert!(held.is_sorted());
}

#[test]
fn replies_a_question_does_not_cover_stay_as_they_are_held() {
    let reply = |seq| MsgRow {
        thread: Some(1),
        ..row(seq, 8, "a reply")
    };
    let mut thread = Thread {
        root: 1,
        replies: Loadable::Ready((2..=6).map(reply).collect::<Vec<_>>().into()),
        ..Thread::default()
    };
    let from_five = Tail { from: 5, newest: 6 };
    let whole = crate::queries::Page {
        next: None,
        ..cut_short((5..=7).map(reply))
    };
    assert!(thread.tail_landed(from_five, whole));
    let held = |thread: &Thread| -> Vec<u64> { thread.rows().map(|row| row.seq).collect() };
    assert_eq!(held(&thread), [2, 3, 4, 5, 6, 7]);
    assert!(thread.tail_landed(from_five, cut_short((20..=22).map(reply))));
    assert_eq!(held(&thread), [20, 21, 22], "the ones between are not held");
    assert!(thread.has_older);
}

#[test]
fn rows_cut_short_join_the_window_they_reach_and_replace_the_one_they_do_not() {
    let (mut cx, view, _) = open_on(Talk::new(), |_| {});
    let land = |cx: &mut TestAppContext, seqs: std::ops::RangeInclusive<u64>| {
        cx.update(&view, |chat, _, cx| {
            let page = crate::room::screenful(cx);
            let room = chat.room.as_mut().expect("the room is open");
            let landed = seqs.map(|seq| row(seq, 7, "a row"));
            room.tail_landed(
                Tail { from: 0, newest: 0 },
                cut_short(landed),
                (page, false),
                cx,
            );
            (held(room), room.has_older)
        })
    };
    let (rows, has_older) = land(&mut cx, 3..=6);
    assert_eq!(rows, (1..=6).collect::<Vec<_>>(), "the rows above stay");
    assert!(!has_older, "and nothing older is said to remain");
    let (rows, has_older) = land(&mut cx, 9..=12);
    assert_eq!(rows, (9..=12).collect::<Vec<_>>());
    assert!(has_older, "the rows between are read on scroll");
}
