//! What the view holds of the open conversation is what the reader reaches from where they stand:
//! rows far from the reader go, a room followed at its tail holds a window off its head, and only
//! a thread the reader opened keeps rows.
use super::*;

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

fn with_thread(room: &mut Room, root: u64) {
    let thread = Thread {
        root,
        ..Thread::default()
    };
    room.threads.insert(root, thread);
}

fn held(room: &Room) -> Vec<u64> {
    (room.messages.ready().into_iter().flatten())
        .map(|row| row.seq)
        .collect()
}

#[test]
fn rows_far_below_a_reader_who_read_up_go_and_the_room_reads_on_as_a_window_off_its_head() {
    let mut room = room_of_rows(100);
    let kept = room.held_past(20, 10);
    assert_eq!(kept, Some(30), "a screenful below the last row shown stays");
    room.keep_to(30);
    assert_eq!(held(&room), (1..=30).collect::<Vec<_>>());
    assert!(room.landed, "the rows below are read again at the foot");
    assert!(!room.at_tail);
}

#[test]
fn rows_within_two_screenfuls_below_stay() {
    let room = room_of_rows(100);
    assert_eq!(room.held_past(80, 10), None);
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
    let mut room = Room {
        threads: [(1, thread)].into(),
        ..Room::default()
    };
    let every_row = |room: &Room| -> Vec<u64> { room.held_rows().map(|row| row.seq).collect() };
    assert_eq!(every_row(&room), [1, 2]);
    room.messages = Loadable::Ready(vec![row(1, 7, "a row"), row(3, 7, "a row")].into());
    assert_eq!(every_row(&room), [1, 3, 2]);
}

#[test]
fn an_open_threads_root_below_stays_with_every_row_above_it() {
    let mut room = Room {
        id: chat_room(),
        ..room_of_rows(100)
    };
    with_thread(&mut room, 60);
    assert_eq!(room.held_past(20, 10), Some(60));
}

#[test]
fn a_comment_lists_replies_keep_no_row_and_leave_with_their_comment() {
    let mut room = room_of_rows(100);
    with_thread(&mut room, 5);
    with_thread(&mut room, 75);
    assert_eq!(
        room.held_past(20, 10),
        Some(30),
        "replies under a comment keep no row below"
    );
    assert!(room.hold_from(80, 10), "nor any row above");
    assert!(
        !room.threads.contains_key(&5),
        "a comment that left takes its replies with it"
    );
    assert!(room.threads.contains_key(&75));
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

#[test]
fn rows_cut_short_join_the_window_they_reach_and_replace_the_one_they_do_not() {
    let (mut cx, view, _) = open_on(Talk::new(), |_| {});
    let land = |cx: &mut TestAppContext, seqs: std::ops::RangeInclusive<u64>| {
        cx.update(&view, |chat, _, cx| {
            let page = crate::room::screenful(cx);
            let room = chat.room.as_mut().expect("the room is open");
            let landed = seqs.map(|seq| row(seq, 7, "a row"));
            room.tail_landed(landed.collect(), true, page, cx);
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
