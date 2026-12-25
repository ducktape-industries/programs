//! A message held on a phone opens by the finger, once the host has said where it stands, with the
//! room in reach around it, and every way out of it puts it back.
use super::*;
use view::testing::drawn_px;
use view::wire::Event;
use view::wire::gpui::{MouseClickEvent, MouseDownEvent, MouseUpEvent};
use view::{ScrollDelta, ScrollEvent, ScrollSource, TouchPhase};

const ROOM: f32 = 540.;

pub(super) fn held(cx: &mut TestAppContext, post: &str) {
    held_at(cx, post, 330.);
}

fn held_at(cx: &mut TestAppContext, post: &str, down: f32) {
    cx.simulate_touch(true);
    cx.simulate_resize(390., 640.);
    cx.run_until_parked();
    let row = cx.interactivity(&format!("chat-message-{post}-row"));
    let handler = row.on_aux_click.expect("a message can be held");
    let position = view::Point {
        x: px(200.),
        y: px(down),
    };
    let click = ClickEvent::Mouse(MouseClickEvent {
        down: MouseDownEvent {
            position,
            ..Default::default()
        },
        up: MouseUpEvent {
            position,
            ..Default::default()
        },
    });
    cx.simulate_event(Event::AuxClick {
        handler,
        event: (&click).into(),
    });
    cx.run_until_parked();
}

pub(super) fn laid(cx: &mut TestAppContext) {
    laid_as_tall(cx, 300., 60.);
}

fn laid_as_tall(cx: &mut TestAppContext, top: f32, tall: f32) {
    cx.simulate_bounds("lifted-from", (0., top), (390., tall));
    laid_with_its_row_out_of_sight(cx, tall);
}

fn laid_with_its_row_out_of_sight(cx: &mut TestAppContext, tall: f32) {
    cx.simulate_bounds("chat-lifted-tall", (0., 100.), (390., tall));
    cx.simulate_bounds("chat-lifted-frame", (0., 100.), (390., ROOM));
    cx.simulate_bounds("chat-lifted-corner", (0., 0.), (1., 1.));
    cx.run_until_parked();
}

fn drags(cx: &mut TestAppContext, on: &str, down: f32, ends: TouchPhase) {
    let half = view::Point {
        x: px(0.),
        y: px(down / 2.),
    };
    for (touch_phase, by) in [
        (TouchPhase::Started, half),
        (TouchPhase::Moved, half),
        (ends, view::Point::default()),
    ] {
        if cx.find(on).is_none() {
            return;
        }
        let event = ScrollEvent {
            delta: ScrollDelta::Pixels(by),
            touch_phase,
            source: ScrollSource::Touch,
            ..Default::default()
        };
        cx.simulate_scroll_wheel(on, event);
        cx.run_until_parked();
    }
}

fn is_open(cx: &TestAppContext) -> bool {
    cx.find("chat-lifted-card").is_some()
}

#[test]
fn a_held_message_opens_where_it_stands_with_the_rest_under_more() {
    let (mut cx, view, _) = opened();
    held(&mut cx, "m3");
    assert!(cx.find("chat-lifted-card").is_none(), "nothing is laid yet");
    view.read(|chat| assert_eq!(chat.menu.as_ref().map(|menu| menu.mode), Some(Mode::Lifted)));
    laid(&mut cx);
    assert!(cx.find("chat-lifted-card").is_some());
    assert!(cx.find("chat-actions-copy").is_some());
    assert!(cx.find("chat-actions-who-can-edit").is_none());
    cx.simulate_click("chat-actions-more");
    cx.run_until_parked();
    assert!(cx.find("chat-actions-who-can-edit").is_some());
    cx.simulate_click("chat-actions-more");
    cx.run_until_parked();
    assert!(cx.find("chat-actions-who-can-edit").is_none());
}

#[test]
fn a_held_message_opens_though_the_list_moved_its_row_out_of_sight() {
    let (mut cx, _view, _) = opened();
    held_at(&mut cx, "m3", 420.);
    let row = cx.node("chat-message-m3-row");
    assert!(!menus::holds(row, "chat-lifted-tall"), "the list lays none");
    laid_with_its_row_out_of_sight(&mut cx, 60.);
    let (above, finger) = (48., 420.);
    let card = cx.style("chat-lifted-card");
    assert_eq!(card.inset.top, Some(px(finger - 60. - above).into()));
}

#[test]
fn a_message_held_again_while_it_is_open_opens_again() {
    let (mut cx, _view, _) = opened();
    for time in ["first", "second"] {
        held(&mut cx, "m3");
        assert!(!is_open(&cx), "{time}: nothing is laid yet");
        laid(&mut cx);
        assert!(is_open(&cx), "{time}");
    }
}

#[test]
fn a_held_message_its_room_lets_go_of_is_put_back() {
    let (mut cx, view, _) = opened();
    held(&mut cx, "m3");
    laid(&mut cx);
    cx.update(&view, |chat, _, cx| {
        let page = crate::room::screenful(cx);
        let room = chat.room.as_mut().expect("the room is open");
        let newer = held::cut_short((9..=12).map(|seq| row(seq, 7, "a row")));
        let tail = crate::questions::Tail { from: 0, newest: 0 };
        room.tail_landed(tail, newer, page, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("chat-message-m3-row").is_none());
    assert!(!is_open(&cx));
    view.read(|chat| assert!(chat.menu.is_none(), "so Back is the room's"));
}

#[test]
fn what_is_done_with_a_held_message_puts_it_back() {
    let (mut cx, view, _) = opened();
    held(&mut cx, "m3");
    laid(&mut cx);
    cx.simulate_click("chat-actions-copy");
    cx.run_until_parked();
    assert!(cx.find("chat-lifted-card").is_none());
    view.read(|chat| assert!(chat.menu.is_none()));
}

#[test]
fn a_long_message_held_shows_its_start_by_the_finger_over_its_dimmed_row() {
    let (mut cx, _view, _) = opened();
    held_at(&mut cx, "m3", 420.);
    laid_as_tall(&mut cx, -200., 1200.);
    let shown = 129.;
    let (above, finger) = (48., 420.);
    let words = cx.style("chat-lifted-message");
    assert_eq!(words.size.height, Some(px(shown).into()));
    let card = cx.style("chat-lifted-card");
    assert_eq!(card.inset.top, Some(px(finger - shown - above).into()));
    assert!(cx.find("chat-lifted-goes-on").is_some(), "its end is faded");
    let row = cx.style("chat-message-m3-row");
    assert_eq!(
        row.opacity, None,
        "the list keeps the words it does not show"
    );
}

#[test]
fn a_short_message_held_is_shown_whole_in_place_of_its_row() {
    let (mut cx, _view, _) = opened();
    held(&mut cx, "m3");
    laid(&mut cx);
    let words = cx.style("chat-lifted-message");
    assert_eq!(words.size.height, Some(px(60.).into()));
    assert!(cx.find("chat-lifted-goes-on").is_none());
    assert_eq!(cx.style("chat-message-m3-row").opacity, Some(0.));
}

#[test]
fn more_unfolded_beside_a_long_message_leaves_a_quarter_of_the_room_and_scrolls() {
    let (mut cx, _view, _) = opened();
    held_at(&mut cx, "m3", 420.);
    laid_as_tall(&mut cx, -200., 1200.);
    cx.simulate_click("chat-actions-more");
    cx.run_until_parked();
    let tall = |length: Option<view::Length>| drawn_px(length).expect("a height in pixels");
    let words = tall(cx.style("chat-lifted-message").size.height);
    let rest = tall(cx.style("chat-lifted-rest").max_size.height);
    let (above, below, line, edges) = (48., 52., 1., 24.);
    let card = above + words + below + line + rest;
    assert!(card <= (ROOM - edges) * 0.75 + 0.01, "{words} {rest}");
    assert!(rest > 52., "a row under More shows: {rest}");
}

#[test]
fn every_way_out_of_a_held_message_puts_it_back() {
    type WayOut = fn(&mut TestAppContext);
    let ways: [(&str, WayOut); 7] = [
        ("a press on the room", |cx| {
            cx.simulate_dismiss("chat-lifted-overlay")
        }),
        ("a press on the message", |cx| {
            cx.simulate_click("chat-lifted-cover")
        }),
        ("back", |cx| cx.simulate_back()),
        ("a drag on the message", |cx| {
            drags(cx, "chat-lifted-cover", 60., TouchPhase::Ended)
        }),
        ("a drag on the reactions", |cx| {
            drags(cx, "chat-actions-quick", 60., TouchPhase::Ended)
        }),
        ("a drag on what is done with it", |cx| {
            drags(cx, "chat-actions-cells", 60., TouchPhase::Ended)
        }),
        ("a drag on the room", |cx| {
            drags(cx, "chat-lifted-shade", -60., TouchPhase::Ended)
        }),
    ];
    for (tall, unfolds) in [(60., false), (60., true), (1200., false), (1200., true)] {
        for (way, goes_out) in ways {
            let (mut cx, view, _) = opened();
            held(&mut cx, "m3");
            laid_as_tall(&mut cx, 300., tall);
            if unfolds {
                cx.simulate_click("chat-actions-more");
                cx.run_until_parked();
            }
            assert!(is_open(&cx), "{way}");
            goes_out(&mut cx);
            cx.run_until_parked();
            assert!(!is_open(&cx), "{way}, {tall} tall, More: {unfolds}");
            view.read(|chat| assert!(chat.menu.is_none(), "{way}"));
        }
    }
}

#[test]
fn a_drag_that_stops_short_or_is_taken_away_leaves_a_held_message_open() {
    let (mut cx, _view, _) = opened();
    held(&mut cx, "m3");
    laid(&mut cx);
    drags(&mut cx, "chat-lifted-cover", 40., TouchPhase::Ended);
    assert!(is_open(&cx), "short of a control's width");
    drags(&mut cx, "chat-lifted-cover", 60., TouchPhase::Cancelled);
    assert!(is_open(&cx), "the finger was taken away");
    drags(&mut cx, "chat-lifted-cover", 40., TouchPhase::Ended);
    assert!(is_open(&cx), "each drag is counted from its own start");
    let turned = ScrollEvent {
        delta: ScrollDelta::Pixels(view::Point {
            x: px(0.),
            y: px(90.),
        }),
        touch_phase: TouchPhase::Moved,
        ..Default::default()
    };
    cx.simulate_scroll_wheel("chat-lifted-shade", turned);
    cx.run_until_parked();
    assert!(is_open(&cx), "a wheel is no drag");
}

#[test]
fn a_held_message_leaves_out_what_the_list_says_of_the_agent_that_wrote_it() {
    let (mut cx, _view, _) = open_on(Talk::new(), debug::with_agent);
    held(&mut cx, "m2");
    assert!(cx.find("chat-message-m2-badge").is_some());
    laid(&mut cx);
    let card = cx.node("chat-lifted-card");
    assert!(menus::holds(card, "chat-message-m2-author"));
    assert!(!menus::holds(card, "chat-message-m2-badge"));
}
