//! A message held on a phone stays where its list has it and is lit there. What is done with it opens
//! apart from it once the host has said where it stands, and every way out puts it away.
use super::*;
use view::methods::FrameLayout;
use view::testing::drawn_px;
use view::wire::gpui::{MouseClickEvent, MouseDownEvent, MouseUpEvent};
use view::wire::{Event, ListCommand, Node};
use view::{ScrollDelta, ScrollEvent, ScrollSource, TouchPhase};

const HEAD: f32 = 100.;
const ROOM: f32 = 540.;
const FOOT: f32 = HEAD + ROOM - 8.;
const VEIL_REACHES: f32 = 4000.;

pub(super) fn held(cx: &mut TestAppContext, post: &str) {
    cx.simulate_touch(true);
    cx.simulate_resize(390., 640.);
    cx.run_until_parked();
    let row = cx.interactivity(&format!("chat-message-{post}-row"));
    let handler = row.on_aux_click.expect("a message can be held");
    let position = view::Point {
        x: px(200.),
        y: px(330.),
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
    cx.simulate_bounds("chat-lifted-row", (0., top), (390., tall));
    laid_around_it(cx);
}

fn laid_around_it(cx: &mut TestAppContext) {
    cx.simulate_bounds("chat-lifted-room", (0., HEAD), (390., ROOM));
    cx.simulate_bounds("chat-lifted-side", (0., 0.), (1., 640.));
    cx.run_until_parked();
}

fn top(cx: &TestAppContext, on: &str) -> f32 {
    drawn_px(cx.style(on).inset.top).expect("a top in pixels")
}

fn lit(cx: &TestAppContext) -> (f32, f32) {
    let tall = drawn_px(cx.style("chat-lifted-veil").size.height).expect("a height in pixels");
    let start = top(cx, "chat-lifted-veil") + VEIL_REACHES;
    let end = start + tall - VEIL_REACHES * 2.;
    let cover = drawn_px(cx.style("chat-lifted-cover").size.height);
    assert_eq!(top(cx, "chat-lifted-cover"), start);
    assert_eq!(cover, Some(end - start), "a press on what is lit is heard");
    (start, end)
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

pub(super) fn is_open(cx: &TestAppContext) -> bool {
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
fn a_held_message_is_drawn_by_its_list_alone_on_no_ground_of_its_own() {
    let (mut cx, _view, _) = opened();
    held(&mut cx, "m3");
    laid(&mut cx);
    let drawn = "chat-message-m3-drawn";
    assert!(menus::holds(cx.node("chat-message-m3-row"), drawn));
    assert!(!menus::holds(cx.node("chat-lifted"), drawn));
    let row = cx.style("chat-message-m3-row");
    assert!(row.background.is_none(), "no band shows around its words");
    assert_eq!(lit(&cx), (300., 360.), "the veil leaves it out");
}

#[test]
fn a_held_message_with_room_around_it_has_its_reactions_over_it_and_the_rest_under_it() {
    let (mut cx, _view, _) = opened();
    held(&mut cx, "m3");
    laid(&mut cx);
    let stands = |cx: &TestAppContext| {
        let reactions = top(cx, "chat-lifted-reactions");
        (reactions, top(cx, "chat-lifted-card"))
    };
    assert_eq!(stands(&cx), (300. - 8. - 50., 360. + 8.));
    cx.simulate_click("chat-actions-more");
    cx.run_until_parked();
    assert_eq!(stands(&cx), (242., 368.), "More moves neither");
}

#[test]
fn a_held_message_right_over_the_field_has_all_of_it_in_one_panel_over_it() {
    let (mut cx, _view, _) = opened();
    held(&mut cx, "m3");
    laid_as_tall(&mut cx, 570., 60.);
    assert!(cx.find("chat-lifted-reactions").is_none());
    let card = cx.node("chat-lifted-card");
    assert!(menus::holds(card, "chat-actions-quick"));
    assert_eq!(top(&cx, "chat-lifted-card"), 570. - 8. - 102.);
    assert_eq!(lit(&cx), (570., 630.));
}

/// Where the reactions and the panel stand for a message at `row` in a list laid at `list`.
fn stands_at(cx: &mut TestAppContext, row: f32, list: (f32, f32)) -> (f32, f32) {
    cx.simulate_bounds("chat-lifted-row", (0., row), (390., 60.));
    cx.simulate_bounds("chat-lifted-room", (0., list.0), (390., list.1));
    cx.simulate_bounds("chat-lifted-side", (0., 0.), (1., 640.));
    cx.run_until_parked();
    let reactions = top(cx, "chat-lifted-reactions");
    (reactions, top(cx, "chat-lifted-card"))
}

#[test]
fn a_message_held_in_a_box_as_tall_as_its_words_opens_over_what_the_veil_covers() {
    let (mut cx, _view, _) = opened();
    super::frame::framed_as(&mut cx, FrameLayout::Fit);
    held(&mut cx, "m3");
    let stands = stands_at(&mut cx, 220., (100., 200.));
    assert_eq!(stands, (220. - 8. - 50., 280. + 8.));
}

#[test]
fn a_message_held_in_a_room_lower_than_the_panel_opens_it_whole() {
    let (mut cx, _view, _) = opened();
    held(&mut cx, "m3");
    let stands = stands_at(&mut cx, 240., (200., 100.));
    assert_eq!(stands, (240. - 8. - 50., 300. + 8.));
}

fn brings_a_row_back(cx: &mut TestAppContext) -> bool {
    let Node::Sensor {
        on_bounds: Some(handler),
        ..
    } = cx.node("chat-lifted-room")
    else {
        panic!("the room says where it stands");
    };
    let told = Event::Bounds {
        handler: *handler,
        x: 0.,
        y: HEAD,
        width: 390.,
        height: ROOM,
    };
    cx.tick(vec![told]);
    let mut asked = frame::timeline_commands(cx);
    asked.extend(frame::asked_until_parked(cx));
    let reveals = |command: &ListCommand| matches!(command, ListCommand::ScrollToRevealItem(_));
    asked.iter().any(reveals)
}

#[test]
fn a_held_message_out_of_sight_is_brought_back_and_opens_by_where_it_comes() {
    let (mut cx, _view, _) = opened();
    held(&mut cx, "m3");
    assert!(brings_a_row_back(&mut cx));
    cx.simulate_bounds("chat-lifted-side", (0., 0.), (1., 640.));
    cx.simulate_bounds("chat-lifted-row", (0., 300.), (390., 60.));
    cx.run_until_parked();
    assert_eq!(top(&cx, "chat-lifted-card"), 368.);
    assert_eq!(lit(&cx), (300., 360.));
}

#[test]
fn a_held_message_in_sight_leaves_its_list_where_it_is() {
    let (mut cx, _view, _) = opened();
    held(&mut cx, "m3");
    cx.simulate_bounds("chat-lifted-row", (0., 300.), (390., 60.));
    assert!(!brings_a_row_back(&mut cx));
}

#[test]
fn a_held_message_laid_past_the_edge_of_its_list_is_brought_back() {
    let (mut cx, _view, _) = opened();
    held(&mut cx, "m3");
    cx.simulate_bounds("chat-lifted-row", (0., HEAD - 60.), (390., 60.));
    assert!(brings_a_row_back(&mut cx));
}

#[test]
fn what_lands_while_a_message_is_held_moves_no_row_until_it_is_put_back() {
    let (mut cx, _view, talk) = opened();
    held(&mut cx, "m3");
    laid(&mut cx);
    talk.rows.borrow_mut().push(row(4, 8, "one more"));
    moved(&mut cx);
    assert!(cx.find("chat-message-m4-row").is_none());
    assert!(is_open(&cx));
    cx.simulate_click("chat-lifted-cover");
    cx.run_until_parked();
    assert!(cx.find("chat-message-m4-row").is_some());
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
        room.tail_landed(tail, newer, (page, false), cx);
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
fn a_held_message_that_fills_the_room_stays_sharp_down_to_the_one_panel_at_its_foot() {
    let (mut cx, _view, _) = opened();
    held(&mut cx, "m3");
    laid_as_tall(&mut cx, -200., 1200.);
    let folded = FOOT - 102.;
    assert!(cx.find("chat-lifted-reactions").is_none());
    assert_eq!(top(&cx, "chat-lifted-card"), folded);
    assert_eq!(lit(&cx), (HEAD, folded));
    cx.simulate_click("chat-actions-more");
    cx.run_until_parked();
    let unfolded = top(&cx, "chat-lifted-card");
    assert_eq!(lit(&cx), (HEAD, unfolded));
    assert!(unfolded < folded, "{unfolded}");
    let most = (ROOM - 16.) * 0.75;
    assert!(FOOT - unfolded <= most + 0.01, "a quarter of it stays lit");
    let rest = drawn_px(cx.style("chat-lifted-rest").max_size.height);
    let rest = rest.expect("a height in pixels");
    assert_eq!(unfolded + 102. + 1. + rest, FOOT);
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
            drags(cx, "chat-lifted-veil", -60., TouchPhase::Ended)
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
    cx.simulate_scroll_wheel("chat-lifted-veil", turned);
    cx.run_until_parked();
    assert!(is_open(&cx), "a wheel is no drag");
}
