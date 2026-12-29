//! What a reader opens where a list rests at its end: pressed in the upper half of its pane it opens
//! down from there, lower down the list keeps its end. Show more leaves the text it stands under where
//! it is in both. A list's last commands stand in the frames that give it none, so a new revision
//! alone says it was told something.
use super::threads::list_rests_at_its_end;
use super::*;
use conversations::frame::{Given, encode};
use view::methods::{FrameLayout, Framing, FramingGiven};
use view::wire::gpui::{KeyboardClickEvent, MouseClickEvent, MouseUpEvent};
use view::wire::{Event, ListCommand, Node};

const TIMELINE: &str = "chat-timeline";
const REPLIES: &str = "chat-thread-below-2-replies";
const MORE: &str = "chat-message-m4-fold-toggle";

fn details() -> Vec<conversations::Block> {
    vec![conversations::Block::Details {
        summary: Vec::new(),
        blocks: vec![conversations::Block::paragraph("line one")],
    }]
}

fn given_last(cx: &TestAppContext, list: &str) -> (u64, Vec<ListCommand>) {
    let Some(Node::List {
        revision, commands, ..
    }) = list_in(cx.node(list))
    else {
        panic!("{list} holds a list");
    };
    (*revision, commands.clone())
}

fn pressed_at(y: f32) -> view::Point<Pixels> {
    view::Point {
        x: px(40.),
        y: px(y),
    }
}

fn by_hand(y: f32) -> ClickEvent {
    ClickEvent::Mouse(MouseClickEvent {
        down: Default::default(),
        up: MouseUpEvent {
            position: pressed_at(y),
            ..Default::default()
        },
    })
}

fn by_the_keys(y: f32) -> ClickEvent {
    ClickEvent::Keyboard(KeyboardClickEvent {
        bounds: Bounds {
            origin: pressed_at(y),
            ..Default::default()
        },
        ..Default::default()
    })
}

fn lets_go_of_its_end(
    cx: &mut TestAppContext,
    (key, click): (&str, ClickEvent),
    lists: &[&str],
) -> Vec<bool> {
    let handler = cx.interactivity(key).on_click.expect("it is pressed");
    let event = (&click).into();
    let obeyed = obeyed(cx, lists);
    let_go_since(cx, obeyed, vec![Event::Click { handler, event }], lists)
}

fn obeyed(cx: &TestAppContext, lists: &[&str]) -> Vec<u64> {
    lists.iter().map(|list| given_last(cx, list).0).collect()
}

fn let_go_since(
    cx: &mut TestAppContext,
    mut obeyed: Vec<u64>,
    mut events: Vec<Event>,
    lists: &[&str],
) -> Vec<bool> {
    let mut let_go = vec![false; lists.len()];
    loop {
        let report = cx.tick(std::mem::take(&mut events));
        for (at, list) in lists.iter().enumerate() {
            let (revision, commands) = given_last(cx, list);
            let is_new = std::mem::replace(&mut obeyed[at], revision) != revision;
            let_go[at] |= is_new & commands.contains(&ListCommand::PauseFollowingTail);
        }
        let is_parked = !report.busy & (report.requests == 0);
        if is_parked {
            return let_go;
        }
    }
}

fn in_a_window(cx: &mut TestAppContext, touch: bool) {
    cx.simulate_touch(touch);
    cx.simulate_resize(800., 600.);
    cx.run_until_parked();
}

#[test]
fn what_opens_in_the_upper_half_of_a_room_at_its_end_opens_down_from_the_press() {
    let summary = "chat-message-m4-block-0-summary";
    for touch in [false, true] {
        let in_a_room = || {
            let talk = Talk::new();
            talk.rows.borrow_mut().push(MsgRow {
                blocks: details(),
                ..row(4, 8, "")
            });
            let (mut cx, ..) = open_on(talk, |_| {});
            in_a_window(&mut cx, touch);
            cx
        };
        let mut cx = in_a_room();
        assert_eq!(
            lets_go_of_its_end(&mut cx, (summary, by_hand(290.)), &[TIMELINE]),
            [true]
        );
        assert!(cx.has_text("line one"), "{:?}", cx.texts());
        let mut cx = in_a_room();
        assert_eq!(
            lets_go_of_its_end(&mut cx, (summary, by_hand(310.)), &[TIMELINE]),
            [false],
            "what stands over it makes room, as it does for a message that comes"
        );
        assert!(cx.has_text("line one"), "{:?}", cx.texts());
        assert_eq!(
            lets_go_of_its_end(&mut cx, (summary, by_hand(100.)), &[TIMELINE]),
            [false],
            "it shuts"
        );
        let mut cx = in_a_room();
        assert_eq!(
            lets_go_of_its_end(&mut cx, (summary, by_the_keys(100.)), &[TIMELINE]),
            [false],
            "the keys press at no place"
        );
        assert!(cx.has_text("line one"), "{:?}", cx.texts());
    }
}

#[test]
fn an_edit_begun_in_the_upper_half_leaves_what_was_read_where_it_is() {
    let (mode, id) = (crate::Mode::Editing, "edited");
    for (y, stays) in [(290., true), (310., false)] {
        let (mut cx, view, _) = opened();
        in_a_window(&mut cx, false);
        let before = obeyed(&cx, &[TIMELINE]);
        cx.update(&view, |chat, window, cx| {
            let from = crate::Spot::Window((40., y));
            chat.open_menu(Pane::Timeline, 1, mode, from, window, cx);
            cx.notify();
        });
        let let_go = let_go_since(&mut cx, before, Vec::new(), &[TIMELINE]);
        assert_eq!(let_go, [stays], "{y}");
        assert!(cx.find("chat-message-editing").is_some());
        let motion = cx.interactivity(id).motion.as_deref();
        let unfolds = motion.is_some_and(|motion| motion.height.is_some());
        assert_eq!(
            unfolds, !stays,
            "over a list that stays, it is there at once"
        );
    }
}

fn with_a_reply(reply: MsgRow) -> (TestAppContext, Entity<Conversation>) {
    let talk = Talk::new();
    talk.replies.borrow_mut().push(MsgRow {
        thread: Some(2),
        ..reply
    });
    let (mut cx, view, _) = open_on(talk, |_| {});
    let route = conversations::link::path(&Address::of(a_page()), None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    in_a_window(&mut cx, false);
    (cx, view)
}

fn opens_the_thread(cx: &mut TestAppContext, view: &Entity<Conversation>) {
    cx.update(view, |chat, _, cx| {
        chat.toggle_thread(InThread::under(2), cx)
    });
    cx.run_until_parked();
    cx.simulate_bounds(REPLIES, (0., 400.), (700., 160.));
    cx.run_until_parked();
}

#[test]
fn a_thread_in_its_box_judges_a_press_by_its_own_halves() {
    let summary = "chat-message-m4-block-0-summary";
    let halves = [(410., [false, true]), (490., [false, false])];
    let ways = halves.map(|half| [(half, false), (half, true)]);
    for ((y, halves), lands_again) in ways.into_iter().flatten() {
        let (mut cx, view) = with_a_reply(MsgRow {
            blocks: details(),
            ..row(4, 8, "")
        });
        opens_the_thread(&mut cx, &view);
        if lands_again {
            let on_a_reply = InThread {
                root: 2,
                reply: Some(4),
            };
            cx.update(&view, |chat, _, cx| chat.toggle_thread(on_a_reply, cx));
            cx.run_until_parked();
            list_rests_at_its_end(&mut cx, REPLIES, 0..usize::MAX);
        }
        assert_eq!(
            lets_go_of_its_end(&mut cx, (summary, by_hand(y)), &[TIMELINE, REPLIES]),
            halves,
            "{y}, landed on again: {lands_again}"
        );
    }
}

fn with_a_long_message(given: Given, layout: FrameLayout) -> TestAppContext {
    let talk = Talk::new();
    let long = row(4, 8, "a long account of it");
    talk.rows.borrow_mut().push(long);
    let (mut cx, ..) = open_on(talk, |_| {});
    in_a_window(&mut cx, false);
    folds_long_ones(&cx, given, layout);
    is_too_tall(&mut cx);
    cx
}

fn folds_long_ones(cx: &TestAppContext, given: Given, layout: FrameLayout) {
    let given = Given {
        fold: true,
        ..given
    };
    cx.host().stream::<FramingGiven>().send(Framing {
        given: encode(&given),
        layout,
        ..Framing::default()
    });
}

fn is_too_tall(cx: &mut TestAppContext) {
    cx.run_until_parked();
    let sensor = "chat-message-m4-fold-0-measure";
    cx.simulate_bounds(sensor, (0., 0.), (300., 900.));
    cx.run_until_parked();
    assert!(cx.has_text("Show more"), "{:?}", cx.texts());
}

fn says_it_is_unfolded(cx: &TestAppContext) -> Option<bool> {
    cx.interactivity(MORE).aria.expanded
}

/// An app takes up the text over a button in the lower half that says it is unfolded.
#[test]
fn the_rest_of_a_long_message_comes_in_under_the_line_read_last_wherever_it_was_asked_for() {
    for touch in [false, true] {
        for press in [by_hand(100.), by_hand(590.), by_the_keys(590.)] {
            let mut cx = with_a_long_message(Given::default(), FrameLayout::Fill);
            cx.simulate_touch(touch);
            cx.run_until_parked();
            assert_eq!(says_it_is_unfolded(&cx), None);
            let let_go = lets_go_of_its_end(&mut cx, (MORE, press), &[TIMELINE]);
            assert_eq!(let_go, [true]);
            assert!(cx.has_text("Show less"), "{:?}", cx.texts());
            assert_eq!(says_it_is_unfolded(&cx), None);
            let let_go = lets_go_of_its_end(&mut cx, (MORE, by_hand(100.)), &[TIMELINE]);
            assert_eq!(let_go, [false], "it shuts");
            assert!(cx.has_text("Show more"), "{:?}", cx.texts());
        }
    }
}

#[test]
fn where_what_frames_it_scrolls_the_message_the_app_hears_that_it_unfolds() {
    let in_a_card = Given {
        in_a_card: true,
        ..Given::default()
    };
    let framed = [
        (Given::default(), FrameLayout::Flow),
        (in_a_card, FrameLayout::Fill),
    ];
    for (given, layout) in framed {
        let mut cx = with_a_long_message(given, layout);
        assert_eq!(says_it_is_unfolded(&cx), Some(false));
        cx.simulate_click(MORE);
        cx.run_until_parked();
        assert!(cx.has_text("Show less"), "{:?}", cx.texts());
        assert_eq!(says_it_is_unfolded(&cx), Some(true));
    }
}

#[test]
fn a_long_reply_in_a_thread_unfolds_down_with_the_list_around_it_standing_too() {
    let (mut cx, view) = with_a_reply(row(4, 8, "a long account of it"));
    folds_long_ones(&cx, Given::default(), FrameLayout::Fill);
    cx.run_until_parked();
    opens_the_thread(&mut cx, &view);
    is_too_tall(&mut cx);
    for list in [TIMELINE, REPLIES] {
        list_rests_at_its_end(&mut cx, list, 0..usize::MAX);
    }
    let lists = [TIMELINE, REPLIES];
    let let_go = lets_go_of_its_end(&mut cx, (MORE, by_hand(490.)), &lists);
    assert_eq!(let_go, [true, true]);
    assert!(cx.has_text("Show less"), "{:?}", cx.texts());
}
