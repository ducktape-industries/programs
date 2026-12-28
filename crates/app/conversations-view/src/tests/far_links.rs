//! A link to a message that is not among the rows held: the reader and the threads they opened stay
//! where they are until the rows around it are read, and stay there, told why, where there is no such
//! message. The first link pressed is the filmed one, a task's link to itself with a number no message
//! of its conversation has.
use super::frame::{framed, landed_told, told};
use super::older::{a_reader_of, answers, room, routes, rows_held, talk_of};
use super::threads::{list_rests_at_its_end, list_shows};
use super::*;
use conversations::frame::{Landed, ThreadOpened};
use view::methods::{FrameAsk, FrameAsking};

const GONE: u64 = 900;
const NEWEST: u64 = 400;
const FAR: u64 = 101;
const LATEST: &str = "chat-jump-latest-button";

type Told = Rc<RefCell<Vec<FrameAsking>>>;

fn answers_all_but(
    cx: &TestAppContext,
    talk: &Talk,
    unread: impl Fn() -> Option<Result<conversations::Reply, view::host::Error>> + 'static,
) {
    let answering = talk.clone();
    let host = cx.host();
    host.handle_or_hold::<Ask<::conversations::Conversations>>(move |query| {
        match matches!(query, conversations::Query::Reread { .. }) {
            true => unread(),
            false => Some(Ok(answers(&answering, query))),
        }
    });
}

fn answers_what_waits(cx: &mut TestAppContext, talk: &Talk) {
    let answering = talk.clone();
    let host = cx.host();
    host.handle::<Ask<::conversations::Conversations>>(move |query| Ok(answers(&answering, query)));
    host.answer_held::<Ask<::conversations::Conversations>>();
    cx.run_until_parked();
}

fn follows(cx: &mut TestAppContext, at: &Address, seq: Option<u64>) {
    routes(cx, at, seq);
    cx.run_until_parked();
}

fn a_reader(talk: &Talk, touch: bool) -> (TestAppContext, Entity<Conversation>, Told) {
    let mut cx = TestAppContext::new();
    a_reader_of(&mut cx, talk);
    let told = told(&mut cx);
    cx.simulate_touch(touch);
    let view = cx.open::<Conversation>();
    cx.memo_checks(false);
    cx.host().stream::<HostSession>().send(session());
    cx.host().stream::<HostVisible>().send(true);
    cx.simulate_resize(800., 600.);
    framed(&mut cx, None, true);
    (cx, view, told)
}

fn reads_the_room(talk: &Talk, touch: bool) -> (TestAppContext, Entity<Conversation>, Told) {
    let (mut cx, view, told) = a_reader(talk, touch);
    follows(&mut cx, &room(), None);
    list_shows(&mut cx, 3..9);
    (cx, view, told)
}

fn landings(told: &Told) -> Vec<Landed> {
    told.borrow().iter().filter_map(landed_told).collect()
}

fn on(seq: u64) -> Landed {
    Landed { at: room(), seq }
}

fn is_not_there() -> String {
    design::sentence(&queries::message_unavailable())
}

fn taken_over(cx: &mut TestAppContext) -> Entity<Conversation> {
    let state = cx.snapshot().expect("its state");
    (cx.restore::<Conversation>(&state)).expect("new code takes it")
}

fn threads_open(view: &Entity<Conversation>) -> Vec<u64> {
    view.read(|chat| {
        let room = chat.room.as_ref().expect("the room is open");
        room.threads.roots().collect()
    })
}

#[test]
fn a_link_to_a_message_that_is_not_there_leaves_the_reader_among_the_rows_they_read() {
    for touch in [false, true] {
        let talk = talk_of(NEWEST, 0);
        let (mut cx, view, told) = reads_the_room(&talk, touch);
        let held = rows_held(&view, Pane::Timeline);
        answers_all_but(&cx, &talk, || None);
        follows(&mut cx, &room(), Some(GONE));
        assert_eq!(rows_held(&view, Pane::Timeline), held, "while it is read");
        assert!(!cx.has_text(&is_not_there()));
        assert!(landings(&told).is_empty());
        answers_what_waits(&mut cx, &talk);
        assert_eq!(rows_held(&view, Pane::Timeline), held, "once it was read");
        assert!(cx.has_text(&is_not_there()), "{:?}", cx.texts());
        assert_eq!(landings(&told), [on(GONE)], "the embedder waits no more");
        cx.simulate_click("chat-room-notice-dismiss");
        assert!(!cx.has_text(&is_not_there()));
    }
}

#[test]
fn a_link_nobody_could_answer_says_why_and_leaves_the_rows_too() {
    let talk = talk_of(NEWEST, 0);
    let (mut cx, view, _) = reads_the_room(&talk, false);
    let held = rows_held(&view, Pane::Timeline);
    let away = || view::host::Error::new("unavailable", "no node answered");
    answers_all_but(&cx, &talk, move || Some(Err(away())));
    follows(&mut cx, &room(), Some(FAR));
    assert_eq!(rows_held(&view, Pane::Timeline), held);
    let why = words::unreadable_room(&design::sentence(&away()));
    assert!(cx.has_text(&why), "{:?}", cx.texts());
}

#[test]
fn a_link_to_a_far_message_closes_the_open_thread_only_as_its_rows_take_the_old_ones_place() {
    let talk = talk_of(NEWEST / 2, 1);
    let (mut cx, view, told) = reads_the_room(&talk, false);
    let held = rows_held(&view, Pane::Timeline);
    let root = held[6];
    cx.simulate_click(&format!("chat-message-m{root}-replies"));
    cx.run_until_parked();
    assert_eq!(threads_open(&view), [root]);
    assert!(!held.contains(&FAR));
    answers_all_but(&cx, &talk, || None);
    follows(&mut cx, &room(), Some(FAR));
    assert_eq!(rows_held(&view, Pane::Timeline), held);
    assert_eq!(threads_open(&view), [root]);
    answers_what_waits(&mut cx, &talk);
    assert!(rows_held(&view, Pane::Timeline).contains(&FAR));
    assert!(!threads_open(&view).contains(&root));
    view.read(|chat| {
        let room = chat.room.as_ref().expect("the room is open");
        assert_eq!((room.landed, room.target), (true, FAR));
    });
    assert_eq!(landings(&told), [on(FAR)]);
}

#[test]
fn a_link_whose_rows_are_being_read_as_new_code_lands_is_landed_on_all_the_same() {
    let talk = talk_of(NEWEST, 0);
    let (mut cx, view, _) = reads_the_room(&talk, false);
    let held = rows_held(&view, Pane::Timeline);
    answers_all_but(&cx, &talk, || None);
    follows(&mut cx, &room(), Some(FAR));
    let view = taken_over(&mut cx);
    cx.host().stream::<HostVisible>().send(true);
    framed(&mut cx, None, true);
    cx.host().stream::<HostSession>().send(session());
    cx.run_until_parked();
    assert_eq!(rows_held(&view, Pane::Timeline), held, "while it is read");
    answers_what_waits(&mut cx, &talk);
    assert!(rows_held(&view, Pane::Timeline).contains(&FAR));
}

#[test]
fn a_room_entered_by_a_link_to_no_message_opens_at_its_newest_and_says_so() {
    for touch in [false, true] {
        let talk = talk_of(NEWEST, 0);
        let (mut cx, view, told) = a_reader(&talk, touch);
        follows(&mut cx, &room(), Some(GONE));
        assert_eq!(rows_held(&view, Pane::Timeline).last(), Some(&NEWEST));
        assert!(cx.has_text(&is_not_there()), "{:?}", cx.texts());
        view.read(|chat| {
            let room = chat.room.as_ref().expect("the room is open");
            assert!(!room.landed, "it goes on with what is written next");
        });
        assert_eq!(landings(&told), [on(GONE)]);
    }
}

#[test]
fn a_link_to_a_reply_that_is_not_there_leaves_the_thread_as_it_reads() {
    let talk = talk_of(2, 3);
    let thread = crate::place::in_thread(&room().place_key(), Some(1));
    let (mut cx, view, _) = a_reader(&talk, false);
    follows(&mut cx, &thread, Some(GONE));
    let held = rows_held(&view, Pane::Thread(1));
    assert_eq!(held, [2, 3, 4], "{:?}", cx.texts());
    assert!(cx.has_text(&is_not_there()), "{:?}", cx.texts());
}

fn reads_replies(query: &conversations::Query) -> bool {
    use conversations::Query;
    let Query::Reread { read, .. } = query else {
        return false;
    };
    let read: Query = read.clone().into();
    matches!(
        read,
        Query::RepliesBetween { .. } | Query::RepliesFrom { .. }
    )
}

fn answers_who_opens_the_thread(cx: &mut TestAppContext, opened: ThreadOpened) {
    let host = cx.host();
    host.handle::<FrameAsk>(move |_| Ok(conversations::frame::encode(&opened)));
    host.answer_held::<FrameAsk>();
    cx.run_until_parked();
}

/// A room at whose first message a thread hangs, entered there, while the embedder has yet to say who
/// opens it and none of its replies are read.
fn enters_at_a_thread(talk: &Talk, touch: bool) -> (TestAppContext, Entity<Conversation>) {
    let (mut cx, view, _) = a_reader(talk, touch);
    let answering = talk.clone();
    cx.host().never::<FrameAsk>();
    (cx.host()).handle_or_hold::<Ask<::conversations::Conversations>>(move |query| {
        (!reads_replies(&query)).then(|| Ok(answers(&answering, query)))
    });
    follows(&mut cx, &room(), Some(1));
    (cx, view)
}

fn shows_the_room(cx: &TestAppContext) -> bool {
    cx.find("chat-message-m1-row").is_some()
}

#[test]
fn a_room_entered_at_a_thread_is_first_drawn_with_its_replies() {
    for touch in [false, true] {
        let talk = talk_of(3, 2);
        let (mut cx, view) = enters_at_a_thread(&talk, touch);
        assert!(!shows_the_room(&cx), "who opens the thread is not said");
        answers_who_opens_the_thread(&mut cx, ThreadOpened::Below);
        assert_eq!(threads_open(&view), [1]);
        assert!(!shows_the_room(&cx), "its replies are being read");
        answers_what_waits(&mut cx, &talk);
        assert!(shows_the_room(&cx), "{:?}", cx.texts());
        assert_eq!(rows_held(&view, Pane::Thread(1)), [2, 3]);
    }
}

#[test]
fn a_room_entered_at_a_thread_opened_beside_it_waits_for_none_of_its_replies() {
    for touch in [false, true] {
        let talk = talk_of(3, 2);
        let (mut cx, view) = enters_at_a_thread(&talk, touch);
        answers_who_opens_the_thread(&mut cx, ThreadOpened::Opened);
        assert!(threads_open(&view).is_empty());
        assert!(shows_the_room(&cx), "{:?}", cx.texts());
    }
}

#[test]
fn a_room_entered_at_a_message_offers_latest_only_to_a_reader_known_to_be_away_from_it() {
    for touch in [false, true] {
        let short = talk_of(3, 0);
        let (mut cx, _view, _) = a_reader(&short, touch);
        follows(&mut cx, &room(), Some(2));
        assert!(cx.find(LATEST).is_none(), "the list has yet to be laid");
        list_rests_at_its_end(&mut cx, "chat-timeline", 0..3);
        assert!(cx.find(LATEST).is_none(), "the newest is in sight");
        let long = talk_of(NEWEST, 0);
        let (mut cx, _view, _) = a_reader(&long, touch);
        follows(&mut cx, &room(), Some(FAR));
        list_shows(&mut cx, 3..9);
        assert!(cx.find(LATEST).is_some(), "{:?}", cx.texts());
        taken_over(&mut cx);
        assert!(cx.find(LATEST).is_some(), "as new code lands");
    }
}
