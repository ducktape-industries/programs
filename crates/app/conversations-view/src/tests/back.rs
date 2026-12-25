//! Coming back to a conversation already received: what is held is drawn at once, before any
//! answer, and only what changed while the reader was away crosses again.
use super::*;
use conversations::frame::Given;

fn framed(cx: &mut TestAppContext, given: Given) {
    cx.host()
        .stream::<view::methods::FramingGiven>()
        .send(view::methods::Framing {
            given: conversations::frame::encode(&given),
            hears: true,
            ..Default::default()
        });
    cx.run_until_parked();
}

pub(super) fn hidden(cx: &mut TestAppContext, hidden: bool) {
    let given = Given {
        hidden,
        ..Given::default()
    };
    framed(cx, given);
}

fn go(cx: &mut TestAppContext, at: &Address) {
    let route = conversations::link::path(at, None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
}

fn thread(root: u64) -> Address {
    crate::place::in_thread(&Address::of(a_page()).place_key(), Some(root))
}

fn reply(seq: u64, root: u64, text: &str) -> MsgRow {
    MsgRow {
        thread: Some(root),
        ..row(seq, 8, text)
    }
}

fn two_threads() -> Talk {
    let talk = Talk::new();
    *talk.replies.borrow_mut() = vec![
        reply(4, 1, "first of one"),
        reply(5, 1, "second of one"),
        reply(6, 2, "first of two"),
    ];
    talk
}

fn crossed(talk: &Talk) -> Vec<u64> {
    let mut crossed = std::mem::take(&mut *talk.crossed.borrow_mut());
    crossed.sort_unstable();
    crossed
}

const OF_THE_SESSION: usize = 3;

pub(super) fn thread_frame(
    talk: Talk,
    prepare: impl FnOnce(&mut TestAppContext),
) -> (TestAppContext, Entity<Conversation>, Talk) {
    let mut cx = TestAppContext::new();
    configure(&mut cx, &talk);
    prepare(&mut cx);
    let view = cx.open::<Conversation>();
    cx.host().stream::<HostSession>().send(session());
    cx.host().stream::<HostVisible>().send(true);
    framed(&mut cx, Given::default());
    go(&mut cx, &thread(1));
    (cx, view, talk)
}

fn in_a_thread_frame() -> (TestAppContext, Entity<Conversation>, Talk) {
    thread_frame(two_threads(), |_| {})
}

fn a_node_that_stands_questions(cx: &mut TestAppContext) {
    let _ = cx.host().stand::<conversations::Conversations>();
    let _ = cx.host().stand::<files::Files>();
    cx.host().handle::<Ask<files::Files>>(|asked| match asked {
        files::Query::ProgramPersonalOf { .. } => Ok(files::Reply::PersonalFolder(None)),
        asked => panic!("unexpected files question: {asked:?}"),
    });
}

fn standing(cx: &TestAppContext) -> (usize, usize) {
    let conversations = cx.host().stand::<conversations::Conversations>();
    let harness = cx.host().stand::<harness::Harness>();
    (conversations.standing(), harness.standing())
}

#[test]
fn a_thread_frame_reads_its_thread_alone_and_going_back_crosses_no_message_again() {
    let (mut cx, view, talk) = in_a_thread_frame();
    assert_eq!(crossed(&talk), [1, 4, 5], "the thread, without its room");
    go(&mut cx, &thread(2));
    assert_eq!(crossed(&talk), [2, 6]);
    assert!(cx.has_text("first of two"));
    view.read(|chat| {
        let room = chat.room.as_ref().expect("the room is open");
        let open: Vec<u64> = room.threads.roots().collect();
        assert_eq!(open, [2], "the thread left stands no question");
    });
    go(&mut cx, &thread(1));
    assert!(cx.has_text("second of one"));
    assert_eq!(crossed(&talk), Vec::<u64>::new(), "all of it is held");
}

#[test]
fn a_link_to_a_reply_lands_on_it_in_the_thread_frame_without_the_room() {
    let (mut cx, view, talk) = in_a_thread_frame();
    crossed(&talk);
    let route = conversations::link::path(&thread(2), Some(6)).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    assert!(cx.has_text("first of two"));
    assert_eq!(crossed(&talk), [2, 2, 6], "each half names the root");
    view.read(|chat| {
        let room = chat.room.as_ref().expect("the room is open");
        assert_eq!(room.focused, Some((Pane::Thread(2), 6)));
    });
}

#[test]
fn a_thread_left_is_drawn_at_once_when_it_opens_again() {
    let (mut cx, _view, _) = in_a_thread_frame();
    go(&mut cx, &thread(2));
    cx.host().never::<Ask<::conversations::Conversations>>();
    go(&mut cx, &thread(1));
    assert!(cx.has_text("first of one"), "{:?}", cx.texts());
    assert!(cx.has_text("second of one"));
}

#[test]
fn an_edit_a_reaction_and_a_reply_made_while_away_show_and_alone_cross() {
    let (mut cx, _view, talk) = in_a_thread_frame();
    go(&mut cx, &thread(2));
    crossed(&talk);
    talk.replies.borrow_mut()[0] = reply(4, 1, "first, edited");
    talk.replies.borrow_mut().push(reply(7, 1, "a new one"));
    go(&mut cx, &thread(1));
    assert!(cx.has_text("first, edited"), "{:?}", cx.texts());
    assert!(!cx.has_text("first of one"));
    assert!(cx.has_text("a new one"));
    assert_eq!(
        crossed(&talk),
        [1, 4, 7],
        "the root counts a reply more, the edited reply and the new one"
    );
}

#[test]
fn a_thread_frame_names_who_reacted_to_its_root() {
    let talk = two_threads();
    let liked = "👍".to_owned();
    talk.rows.borrow_mut()[0].reactions = vec![conversations::Reaction {
        emoji: liked.clone(),
        count: 1,
        reacted_by_me: false,
    }];
    let by = vec![Principal::Account(8)];
    let some = conversations::SomeReactors {
        seq: 1,
        emoji: liked.clone(),
        by,
        more: false,
    };
    *talk.reacted.borrow_mut() = vec![some.clone()];
    let (_cx, view, _) = thread_frame(talk, |_| {});
    view.read(|chat| {
        let room = chat.room.as_ref().expect("the room is open");
        let named = room.reactors.get(&1).and_then(|root| root.get(&liked));
        assert_eq!(named, Some(&some));
    });
}

#[test]
fn a_frame_kept_out_of_sight_stands_no_question_and_shown_again_only_what_changed_crosses() {
    let (mut cx, view, talk) = thread_frame(two_threads(), a_node_that_stands_questions);
    let (of_the_thread, of_its_agents) = standing(&cx);
    assert!(of_the_thread > OF_THE_SESSION);
    assert!(of_its_agents > 0);
    crossed(&talk);
    hidden(&mut cx, true);
    assert_eq!(standing(&cx), (OF_THE_SESSION, 0));
    talk.replies
        .borrow_mut()
        .push(reply(7, 1, "said meanwhile"));
    cx.host().stand::<conversations::Conversations>().moved();
    cx.run_until_parked();
    assert_eq!(crossed(&talk), Vec::<u64>::new());
    hidden(&mut cx, false);
    view.read(|chat| assert_eq!(chat.alone(), Some(1)));
    assert!(cx.has_text("first of one"), "{:?}", cx.texts());
    assert!(cx.has_text("said meanwhile"));
    assert_eq!(crossed(&talk), [1, 7], "the root counts a reply more");
}

#[test]
fn a_frame_shown_again_draws_the_conversation_it_left_before_any_answer() {
    let (mut cx, _view, _) = in_a_thread_frame();
    hidden(&mut cx, true);
    cx.host().never::<Ask<::conversations::Conversations>>();
    hidden(&mut cx, false);
    assert!(cx.has_text("second of one"), "{:?}", cx.texts());
}

#[test]
fn a_place_named_to_a_frame_out_of_sight_opens_once_it_is_shown() {
    let (mut cx, view, talk) = in_a_thread_frame();
    crossed(&talk);
    hidden(&mut cx, true);
    go(&mut cx, &thread(2));
    assert_eq!(crossed(&talk), Vec::<u64>::new(), "nothing is read unseen");
    hidden(&mut cx, false);
    view.read(|chat| assert_eq!(chat.alone(), Some(2)));
    assert!(cx.has_text("first of two"));
    assert_eq!(crossed(&talk), [2, 6]);
}

#[test]
fn a_frame_whose_code_is_replaced_out_of_sight_still_opens_the_conversation_it_left() {
    let (mut cx, _view, _) = in_a_thread_frame();
    hidden(&mut cx, true);
    let snapshot = cx.snapshot().expect("the view hands its state over");
    let restored = cx
        .restore::<Conversation>(&snapshot)
        .expect("new code takes the state");
    hidden(&mut cx, false);
    restored.read(|chat| assert_eq!(chat.alone(), Some(1)));
    assert!(cx.has_text("first of one"), "{:?}", cx.texts());
}

#[test]
fn a_room_left_and_opened_again_is_drawn_at_once_and_crosses_nothing_unchanged() {
    let (mut cx, view, talk) = opened();
    assert_eq!(crossed(&talk), [1, 2, 3]);
    let elsewhere = Address::of(a_page());
    go(&mut cx, &elsewhere);
    view.read(|chat| assert_eq!(chat.room_id(), elsewhere.place_key()));
    crossed(&talk);
    talk.rows.borrow_mut()[1] = row(2, 8, "hi, edited");
    go(&mut cx, &at());
    assert!(cx.has_text("hi, edited"), "{:?}", cx.texts());
    assert_eq!(crossed(&talk), [2], "the edited message alone");
    go(&mut cx, &elsewhere);
    cx.host().never::<Ask<::conversations::Conversations>>();
    go(&mut cx, &at());
    assert!(cx.has_text("a third"), "drawn before any answer");
}

#[test]
fn another_reader_starts_with_nothing_the_last_one_received() {
    let (mut cx, view, _) = opened();
    go(&mut cx, &Address::of(a_page()));
    view.read(|chat| assert_eq!(chat.left.len(), 1));
    cx.host().stream::<HostSession>().send(Session {
        signer: "0304".into(),
        account: Some(8),
        ..session()
    });
    cx.run_until_parked();
    view.read(|chat| assert!(chat.left.is_empty()));
}
