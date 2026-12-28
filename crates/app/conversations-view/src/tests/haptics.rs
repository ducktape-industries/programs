//! What a hand feels of a conversation: each moment sent to the host once, by the name of its feel,
//! and a message pulled aside to answer it.
use super::*;
use harness::{ActivityState, Partial, PartialDelta, Wire};
use view::methods::{Haptic, HostFelt, HostHaptic, HostMethods, Hosted, Submitted};
use view::{ScrollDelta, ScrollEvent, ScrollSource, TouchPhase};

const PULLED: &str = "chat-message-m2-pull";

fn felt(cx: &TestAppContext) -> Vec<Haptic> {
    cx.host().requests::<HostHaptic>()
}

fn on_a_phone_of(
    talk: Talk,
    prepare: impl FnOnce(&mut TestAppContext),
) -> (TestAppContext, Entity<Conversation>) {
    let (mut cx, view, _) = open_on(talk, prepare);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 640.);
    let route = conversations::link::path(&Address::of(a_page()), None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    (cx, view)
}

fn on_a_phone() -> (TestAppContext, Entity<Conversation>) {
    on_a_phone_of(Talk::new(), |_| {})
}

fn drag(cx: &mut TestAppContext, touch_phase: TouchPhase, by: f32) {
    let delta = ScrollDelta::Pixels(view::Point {
        x: px(by),
        y: px(0.),
    });
    let event = ScrollEvent {
        delta,
        touch_phase,
        source: ScrollSource::Touch,
        ..Default::default()
    };
    cx.simulate_scroll_wheel(PULLED, event);
    cx.run_until_parked();
}

fn hears_a_pull(cx: &TestAppContext) -> bool {
    cx.interactivity(PULLED).on_scroll_wheel.is_some()
}

fn glides(cx: &TestAppContext) -> bool {
    let row = cx.interactivity("chat-message-m2-row");
    (row.motion.as_ref()).is_some_and(|motion| motion.moves.is_some())
}

#[test]
fn a_post_taps_as_it_is_sent_and_a_refused_one_says_so_once() {
    let (mut cx, _view) = on_a_phone_of(Talk::new(), |cx| {
        cx.host()
            .handle::<Submit<conversations::Conversations>>(|_| {
                Err(view::host::Error::new(
                    view::methods::refusal::SESSION_LOCKED,
                    "Unlock the key",
                ))
            });
    });
    let editor = format!("draft-{}/editor", Address::of(a_page()).place_key());
    cx.simulate_input(&editor, "on its way");
    assert!(felt(&cx).is_empty());
    cx.simulate_click("send");
    cx.run_until_parked();
    assert!(cx.has_text("Not sent"), "{:?}", cx.texts());
    assert_eq!(felt(&cx), [Haptic::Tap, Haptic::Failed]);
    moved(&mut cx);
    assert_eq!(felt(&cx), [Haptic::Tap, Haptic::Failed]);
}

#[test]
fn an_edit_that_may_have_gone_is_not_felt_to_fail_and_one_refused_is() {
    let (mut cx, _view) = on_a_phone();
    lifted::held(&mut cx, "m1");
    lifted::laid(&mut cx);
    cx.simulate_click("chat-actions-edit");
    cx.run_until_parked();
    let editor = format!("edit-{}-1/editor", Address::of(a_page()).place_key());
    let (frame, until) = ([3; 32], 0);
    let refused = Submitted::Refused {
        frame,
        until,
        refusal: view::host::Error::new("unauthorized", "not yours"),
    };
    let ways = [(Submitted::InDoubt { frame, until }, 0), (refused, 1)];
    for (nth, (said, failures)) in ways.into_iter().enumerate() {
        cx.host()
            .handle::<Submit<conversations::Conversations>>(move |_| Ok(said.clone()));
        cx.simulate_input(&editor, &format!("hello again {nth}"));
        cx.simulate_click("send");
        cx.run_until_parked();
        let felt = felt(&cx);
        let failed = felt.iter().filter(|one| **one == Haptic::Failed);
        assert_eq!(failed.count(), failures, "{felt:?}");
    }
}

#[test]
fn a_message_held_catches_and_the_reaction_put_on_it_touches() {
    let (mut cx, _view) = on_a_phone();
    lifted::held(&mut cx, "m1");
    lifted::laid(&mut cx);
    assert_eq!(felt(&cx), [Haptic::Catch]);
    cx.simulate_click("chat-actions-react-👍");
    cx.run_until_parked();
    assert_eq!(felt(&cx), [Haptic::Catch, Haptic::Touch]);
}

#[test]
fn a_tap_on_a_message_is_silent_and_leaves_nothing_lit_whatever_is_read_of_its_room() {
    let (mut cx, view, _talk) = writing::opened_at(&arriving::general());
    cx.simulate_touch(true);
    cx.run_until_parked();
    let row = "chat-message-m3-row";
    let ground = |cx: &TestAppContext| format!("{:?}", cx.style(row).background);
    let at_rest = ground(&cx);
    for has_older in [true, false] {
        cx.update(&view, |chat, _, cx| {
            let room = chat.room.as_mut().expect("the room it reads");
            room.has_older = has_older;
            cx.notify();
        });
        cx.run_until_parked();
        let is_numbered = cx.interactivity(row).aria.position_in_set.is_some();
        assert_eq!(is_numbered, !has_older);
        cx.simulate_clicks(row, 1);
        cx.run_until_parked();
        assert_eq!(ground(&cx), at_rest);
        view.read(|chat| assert!(chat.menu.is_none()));
        assert!(felt(&cx).is_empty(), "{:?}", felt(&cx));
    }
}

#[test]
fn a_message_pulled_as_wide_as_a_control_catches_once_and_let_go_there_opens_its_thread() {
    let (mut cx, view) = on_a_phone();
    assert!(hears_a_pull(&cx));
    drag(&mut cx, TouchPhase::Started, -30.);
    assert!(felt(&cx).is_empty());
    assert!(cx.find("chat-message-m2-pull-hint").is_some());
    drag(&mut cx, TouchPhase::Moved, -30.);
    drag(&mut cx, TouchPhase::Moved, -30.);
    assert_eq!(felt(&cx), [Haptic::Catch]);
    view.read(|chat| assert!(chat.thread(2).is_none(), "the finger is still down"));
    drag(&mut cx, TouchPhase::Ended, 0.);
    view.read(|chat| assert!(chat.thread(2).is_some()));
    assert_eq!(felt(&cx), [Haptic::Catch]);
}

#[test]
fn a_message_let_go_short_of_it_or_taken_from_the_finger_goes_back_unanswered() {
    let (mut cx, view) = on_a_phone();
    let ends = [(TouchPhase::Ended, 40.), (TouchPhase::Cancelled, 0.)];
    for (ends, back) in ends {
        drag(&mut cx, TouchPhase::Started, -60.);
        assert!(!glides(&cx), "the row is where the finger is");
        drag(&mut cx, TouchPhase::Moved, back);
        drag(&mut cx, ends, 0.);
        view.read(|chat| assert!(chat.thread(2).is_none()));
        assert!(glides(&cx));
        assert!(cx.find("chat-message-m2-pull-hint").is_none());
        drag(&mut cx, TouchPhase::Moved, -90.);
        assert!(glides(&cx), "what the finger's speed adds pulls nothing");
    }
    assert_eq!(felt(&cx), [Haptic::Catch, Haptic::Catch]);
}

#[test]
fn a_message_taken_down_under_the_finger_stands_in_its_place() {
    let talk = Talk::new();
    talk.replies.borrow_mut().push(MsgRow {
        thread: Some(2),
        ..row(4, 8, "a reply keeps it drawn")
    });
    let rows = talk.rows.clone();
    let (mut cx, view) = on_a_phone_of(talk, |_| {});
    drag(&mut cx, TouchPhase::Started, -60.);
    assert!(cx.find("chat-message-m2-pull-hint").is_some());
    rows.borrow_mut()[1].deleted = true;
    moved(&mut cx);
    assert!(!hears_a_pull(&cx));
    assert!(cx.find("chat-message-m2-pull-hint").is_none());
    view.read(|chat| assert!(chat.thread(2).is_none()));
}

#[test]
fn a_message_hears_no_pull_where_nothing_answers_in_a_thread_or_the_app_plays_no_haptic() {
    let talk = Talk::new();
    let off = (conversations::Switch::Threads, false);
    talk.switches.borrow_mut().push(off);
    let (cx, _view) = on_a_phone_of(talk, |_| {});
    assert!(!hears_a_pull(&cx));
    let (cx, _view) = on_a_phone_of(Talk::new(), |cx| {
        cx.host().handle::<HostMethods>(|()| {
            Ok(Hosted {
                level: view::wire::WIRE_LEVEL - 1,
                kinds: Vec::new(),
            })
        });
    });
    assert!(cx.find(PULLED).is_some());
    assert!(!hears_a_pull(&cx));
}

#[test]
fn an_answer_being_written_murmurs_as_it_grows_for_a_reader_who_feels_it() {
    let next_seq = Rc::new(std::cell::Cell::new(3));
    let asked = Rc::new(std::cell::Cell::new(0));
    let (written, asks) = (next_seq.clone(), asked.clone());
    let (mut cx, _view, _) = opened_with(move |cx| {
        cx.host()
            .handle::<Ask<harness::Harness>>(move |query| match query {
                harness::Query::Marks { .. } => Ok(harness::Reply::Marks(harness::PageResponse {
                    height: 1,
                    items: vec![harness::Mark {
                        conversation: 42,
                        agent: 8,
                        place: harness::Place::Part {
                            at: at(),
                            root: None,
                        },
                        state: ActivityState::Answering,
                    }],
                    next: None,
                })),
                harness::Query::WaitsOnProvider { .. } => {
                    Ok(harness::Reply::WaitsOnProvider(Vec::new()))
                }
                harness::Query::TurnsNow { .. } => Ok(harness::Reply::TurnsNow(Vec::new())),
                harness::Query::Drafts { .. } => Ok(harness::Reply::Drafts(Vec::new())),
                harness::Query::PostDetails { .. } => Ok(harness::Reply::PostDetails(empty())),
                harness::Query::PartialSince { thread, .. } => {
                    assert_eq!(thread, 42);
                    asks.set(asks.get() + 1);
                    Ok(harness::Reply::PartialSince(Some(PartialDelta {
                        reply: 1,
                        head: Partial {
                            next_seq: written.get(),
                            ..Partial::new(Wire::AnthropicMessages)
                        },
                        pieces: empty(),
                    })))
                }
                _ => panic!("unexpected harness question"),
            });
    });
    let harness_moved = |cx: &mut TestAppContext| {
        cx.host().stand::<harness::Harness>().moved();
        cx.run_until_parked();
    };
    let murmurs = cx.host().stream::<HostFelt>();
    harness_moved(&mut cx);
    assert_eq!(asked.get(), 0, "read for no one who does not feel it");
    murmurs.send(true);
    cx.run_until_parked();
    assert_eq!(asked.get(), 1);
    assert!(
        felt(&cx).is_empty(),
        "what stood already was not written now"
    );
    next_seq.set(5);
    harness_moved(&mut cx);
    assert_eq!(felt(&cx), [Haptic::Murmur]);
    harness_moved(&mut cx);
    assert_eq!(felt(&cx), [Haptic::Murmur]);
    murmurs.send(false);
    cx.run_until_parked();
    next_seq.set(7);
    harness_moved(&mut cx);
    assert_eq!(felt(&cx), [Haptic::Murmur]);
}
