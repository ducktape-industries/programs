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

fn told_hidden(cx: &mut TestAppContext, hidden: bool) {
    let given = Given {
        hidden,
        ..Given::default()
    };
    framed(cx, given);
}

fn on_the_screen(cx: &mut TestAppContext, visible: bool) {
    cx.host().stream::<HostVisible>().send(visible);
    cx.run_until_parked();
}

pub(super) fn hidden(cx: &mut TestAppContext, hidden: bool) {
    told_hidden(cx, hidden);
    on_the_screen(cx, !hidden);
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

fn reading_thread_1(
    talk: &Talk,
    given: Given,
    route_first: bool,
) -> (TestAppContext, Entity<Conversation>) {
    reading_thread_1_with(talk, given, route_first, |_| {})
}

fn reading_thread_1_with(
    talk: &Talk,
    given: Given,
    route_first: bool,
    prepare: impl FnOnce(&mut TestAppContext),
) -> (TestAppContext, Entity<Conversation>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx, talk);
    prepare(&mut cx);
    let view = cx.open::<Conversation>();
    cx.host().stream::<HostSession>().send(session());
    cx.host().stream::<HostVisible>().send(true);
    let answering = talk.clone();
    cx.host()
        .handle_or_hold::<Ask<conversations::Conversations>>(move |query| {
            let reads_replies = matches!(
                query,
                conversations::Query::Reread {
                    read: conversations::Rows::Replies { .. },
                    ..
                }
            );
            (!reads_replies).then(|| Ok(answering.answer(query)))
        });
    if route_first {
        go(&mut cx, &thread(1));
    }
    framed(&mut cx, given);
    if !route_first {
        go(&mut cx, &thread(1));
    }
    (cx, view)
}

fn answers_what_it_held(
    cx: &mut TestAppContext,
    answer: impl Fn(conversations::Query) -> Result<conversations::Reply, view::host::Error> + 'static,
) {
    cx.host()
        .handle::<Ask<conversations::Conversations>>(answer);
    cx.host().answer_held::<Ask<conversations::Conversations>>();
    cx.run_until_parked();
}

fn handed(talk: &Talk, of: &Address) -> Given {
    let root = MsgRow {
        root_key: of.root_key(),
        ..talk.root(1).expect("the thread's message")
    };
    Given {
        root_row: conversations::frame::encode(&root),
        ..Given::default()
    }
}

fn standing(cx: &TestAppContext) -> (usize, usize) {
    let conversations = cx.host().stand::<conversations::Conversations>();
    let agents = cx.host().stand::<agents_trait::Asked>();
    (conversations.standing(), agents.standing())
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
fn a_thread_opened_from_its_message_shows_it_at_once_and_its_replies_under_it_once_read() {
    for route_first in [false, true] {
        let talk = two_threads();
        let given = handed(&talk, &Address::of(a_page()));
        let (mut cx, _view) = reading_thread_1(&talk, given, route_first);
        assert!(cx.has_text("hello"), "{:?}", cx.texts());
        assert!(cx.is_reading("Reading replies"), "{:?}", cx.texts());
        assert!(cx.find("chat-replies-loading").is_none());
        let answering = talk.clone();
        answers_what_it_held(&mut cx, move |query| Ok(answering.answer(query)));
        assert!(cx.has_text("hello"));
        assert!(cx.has_text("second of one"));
        let risen = super::arriving::rises(&cx, "m5");
        assert_eq!(risen, None, "read with the thread, and new to nobody");
        let latest = cx.find("chat-thread-jump-latest-button");
        assert!(latest.is_none(), "it opens at its newest reply");
    }
}

#[test]
fn a_thread_first_drawn_says_who_wrote_its_message_and_on_which_day_as_the_room_it_opened_from() {
    const NOON: u64 = 86_400_000 * 400 + 43_200_000;
    for wrote in [NOON, NOON - 86_400_000] {
        let talk = two_threads();
        let page = Address::of(a_page());
        talk.rows.borrow_mut()[0].time = wrote;
        talk.rows.borrow_mut()[0].root_key = page.root_key();
        let mut asked_by = None;
        let (mut room, view, _) = open_on(talk.clone(), |cx| {
            roster(cx, vec![person(7, "eddy"), person(8, "ada")]);
            let opened = conversations::frame::ThreadOpened::Opened;
            asked_by = Some(super::frame::thread_opened_by(cx, opened));
        });
        let asked = asked_by.expect("the frame's ask is answered");
        framed(&mut room, Given::default());
        go(&mut room, &page);
        room.host()
            .stream::<view::methods::ChainHeads>()
            .send(view::methods::Head {
                time: NOON,
                ..Default::default()
            });
        room.run_until_parked();
        room.update(&view, |chat, _, cx| {
            cx.notify();
            chat.open_thread(InThread::under(1), cx);
        });
        room.run_until_parked();
        let given = Given {
            root_row: asked.borrow()[0].root_row.clone(),
            ..Given::default()
        };
        let (thread, _view) = reading_thread_1_with(&talk, given, true, |cx| {
            cx.host().never::<Ask<Identity>>();
        });
        let day = match wrote == NOON {
            true => words::TODAY.said(),
            false => words::YESTERDAY.said(),
        };
        for said in ["hello", "eddy", day] {
            assert!(room.has_text(said), "the room, {said}: {:?}", room.texts());
            assert!(thread.has_text(said), "{said}: {:?}", thread.texts());
        }
    }
}

#[test]
fn a_thread_opened_from_a_message_with_no_replies_says_so_at_once() {
    let talk = Talk::new();
    let given = handed(&talk, &Address::of(a_page()));
    let (cx, _view) = reading_thread_1(&talk, given, true);
    assert!(cx.has_text("hello"));
    assert!(cx.has_text(&words::NO_REPLIES), "{:?}", cx.texts());
    assert!(!cx.is_reading("Reading replies"));
}

#[test]
fn a_thread_that_could_not_be_read_says_so_and_shows_nothing_as_read() {
    let talk = two_threads();
    let given = handed(&talk, &Address::of(a_page()));
    let (mut cx, _view) = reading_thread_1(&talk, given, true);
    let answering = talk.clone();
    answers_what_it_held(&mut cx, move |query| match query {
        conversations::Query::Reread { .. } => {
            Err(view::host::Error::new("unavailable", "no node answered"))
        }
        query => Ok(answering.answer(query)),
    });
    assert!(!cx.has_text("hello"), "{:?}", cx.texts());
    assert!(!cx.is_reading("Reading replies"));
    let texts = cx.texts();
    let is_offered_again = texts.iter().any(|text| text.contains("no node answered"));
    assert!(is_offered_again, "{texts:?}");
}

#[test]
fn a_message_handed_for_another_conversation_is_not_shown_in_this_one() {
    for route_first in [false, true] {
        let talk = two_threads();
        let given = handed(&talk, &super::arriving::general());
        let (cx, _view) = reading_thread_1(&talk, given, route_first);
        assert!(!cx.has_text("hello"), "{:?}", cx.texts());
        assert!(cx.find("chat-replies-loading").is_some());
    }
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
fn a_frame_kept_out_of_sight_says_nothing_so_none_of_it_shows_as_it_comes_back() {
    let (mut cx, _view, _) = in_a_thread_frame();
    hidden(&mut cx, true);
    assert_eq!(cx.texts(), Vec::<String>::new());
    hidden(&mut cx, false);
    assert!(cx.has_text("second of one"), "{:?}", cx.texts());
}

#[test]
fn a_frame_put_away_stands_as_it_was_until_it_is_off_the_screen() {
    let (mut cx, _view, talk) = thread_frame(two_threads(), a_node_that_stands_questions);
    let drawn = cx.texts();
    crossed(&talk);
    told_hidden(&mut cx, true);
    assert_eq!(
        cx.texts(),
        drawn,
        "the page it is in slides off with its words"
    );
    on_the_screen(&mut cx, false);
    assert_eq!(cx.texts(), Vec::<String>::new());
    assert_eq!(standing(&cx), (OF_THE_SESSION, 0));
    assert_eq!(crossed(&talk), Vec::<u64>::new());
}

#[test]
fn what_is_handed_to_a_frame_put_away_moves_nothing_in_what_still_stands() {
    let (mut cx, view, _) = opened();
    let given = Given {
        entry: Some(1),
        ..Given::default()
    };
    framed(&mut cx, given);
    told_hidden(&mut cx, true);
    view.read(|chat| assert_eq!(chat.reads.boundary, 1));
}

#[test]
fn a_frame_shown_again_while_it_is_still_on_the_screen_never_left() {
    let (mut cx, view, talk) = in_a_thread_frame();
    let drawn = cx.texts();
    crossed(&talk);
    told_hidden(&mut cx, true);
    told_hidden(&mut cx, false);
    assert_eq!(cx.texts(), drawn);
    on_the_screen(&mut cx, false);
    view.read(|chat| {
        assert_eq!(
            chat.alone(),
            Some(1),
            "a pane behind another keeps its place"
        )
    });
    assert_eq!(crossed(&talk), Vec::<u64>::new());
}

#[test]
fn a_place_named_to_a_frame_still_on_its_way_off_opens_once_it_is_shown() {
    let (mut cx, view, talk) = in_a_thread_frame();
    crossed(&talk);
    told_hidden(&mut cx, true);
    go(&mut cx, &thread(2));
    assert_eq!(crossed(&talk), Vec::<u64>::new());
    told_hidden(&mut cx, false);
    view.read(|chat| assert_eq!(chat.alone(), Some(2)));
    assert!(cx.has_text("first of two"));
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
fn a_room_read_for_the_first_time_shows_its_field_with_its_messages() {
    const COVER: &str = "chat-room-comes";
    let unread = |cx: &mut TestAppContext| {
        cx.host().never::<Ask<::conversations::Conversations>>();
    };
    let (cx, _view, _) = opened_with(unread);
    assert!(cx.find(COVER).is_some());
    assert!(cx.find("chat-messages-loading").is_some());
    let (mut cx, view, _) = opened_with(|cx| {
        cx.host()
            .refuse::<Ask<::conversations::Conversations>>("too_large", "too many rows");
    });
    assert!(cx.find(COVER).is_none(), "what was refused is said");
    unread(&mut cx);
    cx.update(&view, |chat, _, cx| chat.retry_read(Pane::Timeline, cx));
    cx.run_until_parked();
    assert!(cx.find("chat-messages-loading").is_some());
    assert!(
        cx.find(COVER).is_none(),
        "the field in use stays on the screen"
    );
    let (mut cx, view, _) = opened();
    assert!(cx.find(COVER).is_none());
    unread(&mut cx);
    cx.update(&view, |chat, _, cx| {
        let room = chat.room_id();
        chat.enter(room, crate::room::Landing::Newest, cx);
    });
    cx.run_until_parked();
    assert!(cx.find("chat-messages-loading").is_some());
    assert!(cx.find(COVER).is_none(), "nor does it go for other rows");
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
