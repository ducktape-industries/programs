//! A room laid out as the list of its topics (`Given::topics`): what a topic's row says, the press that
//! opens one beside the list, and the one the room asks for where its reader chose none.
use super::frame::{places_of, thread_opened_by, told};
use super::korean::{is_korean, read_in};
use super::linear::reply;
use super::linked::{Works, done, says, standing, task, tasks_wrote, waits_on};
use super::shared_replies::a_page_showing_the_shared_reply;
use super::standstill::{LINE, still, waiting};
use super::*;
use conversations::frame::{Given, ThreadOpen, ThreadOpened, Topics};
use view::CursorStyle;
use view::methods::{Framing, FramingGiven, PartRead, ReadPart, WatchReadParts};

const CARD: &str = "chat-message-m2-card";

type Asked = Rc<RefCell<Vec<ThreadOpen>>>;

struct Listed {
    cx: TestAppContext,
    view: Entity<Conversation>,
    talk: Talk,
    asked: Asked,
}

fn whole_width() -> Given {
    Given {
        full_width: true,
        ..Given::default()
    }
}

fn given(cx: &mut TestAppContext, topics: Option<Topics>) {
    let whole = whole_width();
    framed_by(cx, Given { topics, ..whole });
}

fn framed_by(cx: &mut TestAppContext, given: Given) {
    cx.host().stream::<FramingGiven>().send(Framing {
        given: conversations::frame::encode(&given),
        hears: true,
        ..Framing::default()
    });
    cx.run_until_parked();
}

fn beside(cx: &mut TestAppContext, open: Option<u64>) {
    given(cx, Some(Topics { open }));
}

fn routed(cx: &mut TestAppContext, seq: Option<u64>) {
    let route = conversations::link::path(&Address::of(a_page()), seq).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
}

fn at_first(talk: Talk, works: &Works, routed_to: Option<u64>, open: Option<u64>) -> Listed {
    let mut asked = None;
    let (mut cx, view, talk) = open_on(talk, |cx| {
        works.serve(cx);
        let _ = told(cx);
        asked = Some(thread_opened_by(cx, ThreadOpened::Opened));
        let people = [(7, "eddy"), (8, "ada"), (9, "bo")];
        roster(cx, people.map(|(n, name)| person(n, name)).into());
    });
    cx.simulate_resize(360., 800.);
    routed(&mut cx, routed_to);
    beside(&mut cx, open);
    let asked = asked.expect("the frame's ask is answered");
    Listed {
        cx,
        view,
        talk,
        asked,
    }
}

fn listed(talk: Talk, open: Option<u64>) -> Listed {
    at_first(talk, &Works::default(), None, open)
}

fn answered(text: &str) -> Talk {
    let talk = Talk::new();
    talk.replies.borrow_mut().push(reply(10, 2, 8, text));
    talk
}

fn opens(root: u64, unasked: bool) -> ThreadOpen {
    ThreadOpen {
        at: Address::of(a_page()),
        root,
        seq: None,
        landing: false,
        reply: false,
        root_row: Vec::new(),
        unasked,
    }
}

fn has_unread_replies(cx: &mut TestAppContext) {
    let asked = cx.host().requests::<WatchReadParts>();
    let asked = asked.last().expect("where the reader stands is followed");
    let read = |part: &ReadPart| PartRead {
        unread_notices: part.thread.is_some().into(),
        ..PartRead::default()
    };
    let read = asked.iter().map(read).collect();
    cx.host().stream::<WatchReadParts>().send(read);
    cx.run_until_parked();
}

fn holds(cx: &TestAppContext, text: &str) -> bool {
    says(cx, CARD).iter().any(|said| said == text)
}

#[test]
fn a_topic_is_whose_it_is_its_words_and_its_newest_answer_with_nothing_to_press_in_it() {
    let Listed { mut cx, .. } = listed(answered("on it"), Some(3));
    for said in ["ada", "hi there", "ada: on it", "1"] {
        assert!(holds(&cx, said), "{said}: {:?}", says(&cx, CARD));
    }
    for control in ["avatar", "replies", "thread", "more"] {
        let control = format!("chat-message-m2-{control}");
        assert!(cx.find(&control).is_none(), "{control}");
    }
    given(&mut cx, None);
    assert!(cx.find("chat-message-m2-replies").is_some(), "as before");
    assert!(!holds(&cx, "ada: on it"));
}

#[test]
fn a_press_on_a_topic_opens_it_beside_the_list_which_shows_the_one_that_is() {
    let Listed { mut cx, asked, .. } = listed(answered("on it"), Some(3));
    let is_shown = |cx: &TestAppContext, seq: u64| {
        let row = cx.interactivity(&format!("chat-message-m{seq}"));
        row.aria.selected
    };
    assert_eq!(
        [2, 3].map(|seq| is_shown(&cx, seq)),
        [Some(false), Some(true)]
    );
    assert!(asked.borrow().is_empty(), "one stands beside already");
    cx.simulate_click("chat-message-m2");
    cx.run_until_parked();
    assert_eq!(places_of(&asked), [opens(2, false)]);
    beside(&mut cx, Some(2));
    assert_eq!(
        [2, 3].map(|seq| is_shown(&cx, seq)),
        [Some(true), Some(false)]
    );
}

#[test]
fn the_answers_to_a_deleted_message_are_still_opened_from_its_row() {
    let talk = answered("on it");
    talk.rows.borrow_mut()[1].deleted = true;
    talk.rows.borrow_mut()[2].deleted = true;
    let Listed { mut cx, asked, .. } = listed(talk, Some(1));
    assert!(cx.find("chat-message-m3").is_none(), "nobody answered it");
    let over = cx.style("chat-message-m2").mouse_cursor;
    assert_eq!(over, Some(CursorStyle::PointingHand));
    cx.simulate_click("chat-message-m2");
    cx.run_until_parked();
    assert_eq!(places_of(&asked), [opens(2, false)]);
}

#[test]
fn a_room_with_none_beside_asks_once_for_the_newest_and_never_for_one_that_comes_later() {
    let Listed {
        mut cx,
        view,
        talk,
        asked,
    } = listed(Talk::new(), None);
    assert_eq!(places_of(&asked), [opens(3, true)]);
    cx.update(&view, |_, _, cx| cx.notify());
    cx.run_until_parked();
    beside(&mut cx, Some(3));
    talk.rows.borrow_mut().push(row(4, 8, "another"));
    moved(&mut cx);
    assert!(cx.has_text("another"));
    assert_eq!(asked.borrow().len(), 1, "the reader stays where they read");
    beside(&mut cx, None);
    assert_eq!(places_of(&asked).last(), Some(&opens(4, true)));
}

#[test]
fn a_room_opened_on_a_message_asks_for_that_one() {
    let works = Works::default();
    let Listed { asked, .. } = at_first(Talk::new(), &works, Some(1), None);
    assert_eq!(places_of(&asked), [opens(1, true)]);
}

#[test]
fn the_readers_own_topic_opens_beside_the_list_once_the_network_lists_it() {
    let Listed {
        mut cx,
        view,
        talk,
        asked,
    } = listed(Talk::new(), Some(2));
    let draft = format!("draft-{}", Address::of(a_page()).place_key());
    cx.simulate_input(&format!("{draft}/editor"), "a question");
    cx.simulate_click(&format!("{draft}/send"));
    cx.run_until_parked();
    assert!(asked.borrow().is_empty(), "it has no number yet");
    let message_id = waiting_id(&view);
    let over = cx.style(&format!("chat-message-{message_id}")).mouse_cursor;
    assert_eq!(over, Some(CursorStyle::Arrow), "so its row opens nothing");
    let listed = MsgRow {
        message_id,
        ..row(4, 7, "a question")
    };
    talk.rows.borrow_mut().push(listed);
    moved(&mut cx);
    assert_eq!(places_of(&asked), [opens(4, true)]);
}

#[test]
fn a_reader_who_went_to_another_topic_since_they_posted_is_left_there() {
    for by_a_press in [true, false] {
        let Listed {
            mut cx,
            view,
            talk,
            asked,
        } = listed(Talk::new(), Some(2));
        let draft = format!("draft-{}", Address::of(a_page()).place_key());
        cx.simulate_input(&format!("{draft}/editor"), "a question");
        cx.simulate_click(&format!("{draft}/send"));
        cx.run_until_parked();
        if by_a_press {
            cx.simulate_click("chat-message-m1");
            cx.run_until_parked();
        }
        beside(&mut cx, Some(1));
        let before = asked.borrow().len();
        let listed = MsgRow {
            message_id: waiting_id(&view),
            ..row(4, 7, "a question")
        };
        talk.rows.borrow_mut().push(listed);
        moved(&mut cx);
        assert_eq!(asked.borrow().len(), before, "by a press: {by_a_press}");
    }
}

#[test]
fn a_reply_said_in_the_room_too_stands_for_the_thread_it_is_in() {
    let mut asked = None;
    let (mut cx, _view) = a_page_showing_the_shared_reply(3, false, |cx| {
        let _ = told(cx);
        asked = Some(thread_opened_by(cx, ThreadOpened::Opened));
    });
    beside(&mut cx, Some(1));
    has_unread_replies(&mut cx);
    let is_shown = |cx: &TestAppContext| cx.interactivity("chat-message-m5").aria.selected;
    let is_new = |cx: &TestAppContext| {
        let said = says(cx, "chat-message-m5-card");
        said.iter().any(|said| said == "New")
    };
    assert_eq!((is_shown(&cx), is_new(&cx)), (Some(false), true));
    cx.simulate_click("chat-message-m5");
    cx.run_until_parked();
    let its_thread = ThreadOpen {
        seq: Some(5),
        ..opens(2, false)
    };
    let asked = asked.expect("the frame's ask is answered");
    assert_eq!(places_of(&asked), [its_thread]);
    beside(&mut cx, Some(2));
    assert_eq!((is_shown(&cx), is_new(&cx)), (Some(true), false));
}

#[test]
fn a_topic_says_how_what_links_its_thread_stands_and_what_waits_before_what_is_over() {
    let works = Works::default();
    works
        .standings
        .replace(vec![(7, waits_on(8)), (6, standing(done(), 0))]);
    let talk = answered("on it");
    let linking = [6, 7].map(|n| conversations::Linking {
        root: 2,
        seq: 10,
        link: task(n),
    });
    talk.linking.replace(linking.into());
    let Listed { mut cx, .. } = at_first(talk, &works, None, Some(3));
    assert!(holds(&cx, "Waiting"), "{:?}", says(&cx, CARD));
    works
        .standings
        .replace([6, 7].map(|n| (n, standing(done(), 0))).into());
    tasks_wrote(&mut cx);
    assert!(holds(&cx, "Done"), "{:?}", says(&cx, CARD));
    assert!(!holds(&cx, "Waiting"));
}

#[test]
fn a_topic_no_ai_account_answers_waits_and_the_list_says_why_until_it_stands_beside() {
    let works = waiting(&[2], still(None, Vec::new()));
    let Listed { mut cx, .. } = at_first(Talk::new(), &works, None, Some(3));
    assert!(holds(&cx, "Waiting"), "{:?}", says(&cx, CARD));
    assert!(cx.find(LINE).is_some(), "{:?}", cx.texts());
    beside(&mut cx, Some(2));
    assert!(cx.find(LINE).is_none(), "the thread beside says it");
    works.still.replace(None);
    cx.host().stand::<harness::Harness>().moved();
    cx.run_until_parked();
    assert!(holds(&cx, "Working"), "{:?}", says(&cx, CARD));
}

#[test]
fn a_topic_answered_since_its_reader_was_there_says_so_until_it_stands_beside() {
    let Listed { mut cx, .. } = listed(answered("on it"), Some(3));
    assert!(!holds(&cx, "New"));
    has_unread_replies(&mut cx);
    assert!(holds(&cx, "New"), "{:?}", says(&cx, CARD));
    assert!(!holds(&cx, "1"), "one thing at the end of its line");
    read_in(&mut cx, "ko-KR");
    assert!(holds(&cx, "새 글"), "{:?}", says(&cx, CARD));
    is_korean(&cx);
    read_in(&mut cx, "en-GB");
    beside(&mut cx, Some(2));
    assert!(!holds(&cx, "New"));
}

#[test]
fn new_code_draws_the_list_at_once_and_knows_what_its_reader_opened() {
    let works = Works::default();
    let Listed { mut cx, asked, .. } = at_first(answered("on it"), &works, None, None);
    let stands_beside = |cx: &mut TestAppContext, open| {
        let topics = Some(Topics { open: Some(open) });
        let entry = Some(1);
        framed_by(
            cx,
            Given {
                topics,
                entry,
                ..whole_width()
            },
        );
    };
    asked.borrow_mut().clear();
    stands_beside(&mut cx, 3);
    assert!(holds(&cx, "New"), "{:?}", says(&cx, CARD));
    stands_beside(&mut cx, 2);
    stands_beside(&mut cx, 3);
    let state = cx.snapshot().expect("the view hands its state over");
    (cx.restore::<Conversation>(&state)).expect("new code takes the state");
    assert!(holds(&cx, "hi there"), "{:?}", says(&cx, CARD));
    assert!(
        cx.find("chat-message-m2-replies").is_none(),
        "a topic's row"
    );
    assert!(!holds(&cx, "New"), "the reader opened it");
    let row = cx.interactivity("chat-message-m3");
    assert_eq!(row.aria.selected, Some(true), "the one beside");
    stands_beside(&mut cx, 3);
    assert!(!holds(&cx, "New"));
    assert!(asked.borrow().is_empty(), "one stands beside already");
}

#[test]
fn new_code_opens_the_topic_its_reader_began_once_it_may_ask() {
    let Listed {
        mut cx,
        view,
        talk,
        asked,
    } = listed(Talk::new(), Some(2));
    let draft = format!("draft-{}", Address::of(a_page()).place_key());
    cx.simulate_input(&format!("{draft}/editor"), "a question");
    cx.simulate_click(&format!("{draft}/send"));
    cx.run_until_parked();
    let listed = MsgRow {
        message_id: waiting_id(&view),
        ..row(4, 7, "a question")
    };
    talk.rows.borrow_mut().push(listed);
    let state = cx.snapshot().expect("the view hands its state over");
    let view = (cx.restore::<Conversation>(&state)).expect("new code takes the state");
    assert!(view.read(|chat| chat.shown(Pane::Timeline).row(4).is_some()));
    assert!(asked.borrow().is_empty(), "no embedder is heard yet");
    beside(&mut cx, Some(2));
    assert_eq!(places_of(&asked), [opens(4, true)]);
}
