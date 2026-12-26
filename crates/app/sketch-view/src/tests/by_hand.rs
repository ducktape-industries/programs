//! The paper is drawn on as a hand draws on it: down, across and up, all of it on the paper.
use super::large::{at_the_start_of, beside, boxes, moves_to, presses_at};
use super::*;

fn lifts_at(cx: &mut TestAppContext, position: view::Point<Pixels>) {
    let up = MouseUpEvent {
        button: MouseButton::Left,
        position,
        ..Default::default()
    };
    cx.simulate_mouse_up("paper", up);
    cx.run_until_parked();
}

fn drags(cx: &mut TestAppContext, from: (f32, f32), to: (f32, f32)) {
    let at = |(x, y): (f32, f32)| view::Point { x: px(x), y: px(y) };
    let halfway = ((from.0 + to.0) / 2., (from.1 + to.1) / 2.);
    presses_at(cx, at(from));
    moves_to(cx, at(halfway));
    lifts_at(cx, at(to));
}

fn takes(cx: &mut TestAppContext, tool: &str) {
    cx.simulate_focus("paper");
    cx.simulate_key_down("paper", tool);
}

#[test]
fn a_line_ends_where_the_hand_lifts_and_stays_as_the_next_is_drawn() {
    let (mut cx, editor) = beside(vec![]);
    takes(&mut cx, "d");
    let lines = |cx: &mut TestAppContext| {
        cx.update(&editor, |v, _, _| {
            let scene = &v.editor.paper.scene;
            let lines = scene.order.iter().map(|id| scene.objects[id].points);
            lines.collect::<Vec<_>>()
        })
    };
    drags(&mut cx, (300., 300.), (400., 340.));
    assert_eq!(lines(&mut cx), [3]);
    let elsewhere = view::Point {
        x: px(500.),
        y: px(90.),
    };
    moves_to(&mut cx, elsewhere);
    drags(&mut cx, (300., 400.), (400., 440.));
    assert_eq!(lines(&mut cx), [3, 3]);
}

#[test]
fn whatever_a_drag_does_it_ends_as_the_hand_lifts() {
    let (mut cx, editor) = beside(boxes(1));
    kept::go(&mut cx, "7");
    let is_held = |cx: &mut TestAppContext| {
        cx.update(&editor, |v, _, _| {
            let hand = &v.editor.hand;
            hand.gesture.as_ref().or(hand.join.as_ref()).is_some()
        })
    };
    let edge = at_the_start_of(&mut cx, &editor, 1);
    presses_at(&mut cx, edge);
    assert!(is_held(&mut cx));
    lifts_at(&mut cx, edge);
    assert!(!is_held(&mut cx), "a chosen box goes on moving");
    for tool in ["v", "h", "d", "a", "r", "e", "n"] {
        takes(&mut cx, tool);
        drags(&mut cx, (300., 300.), (400., 340.));
        assert!(!is_held(&mut cx), "{tool} goes on");
    }
}
