//! A clipped photo and a gallery hear the same stream, including interleaved inputs.
use super::*;
use Action::*;
use Direction::*;
use TouchPhase::*;
use view::wire::gpui::{point, size};

const IMAGE: (u32, u32) = (1600, 400);
fn pane(w: f32, h: f32) -> Action {
    Action::Bounds(view::Bounds::new(
        point(px(500.), px(50.)),
        size(px(w), px(h)),
    ))
}
struct Sheets;

impl Pages for Sheets {
    fn name(&self, _: usize) -> &str {
        "sheet.png"
    }

    fn picture(&self, _: usize) -> Option<(Img, (u32, u32))> {
        None
    }

    fn chunks(&self, _: usize) -> Option<Option<Vec<[u8; 32]>>> {
        None
    }
}

fn open(n: u64) -> Gallery<Sheets> {
    Gallery::of(("post".into(), (0..n).collect()), Sheets, 0, true)
}

fn send(g: &mut Gallery<Sheets>, actions: &[Action]) -> Draw {
    for &action in actions {
        g.apply(action, Some(IMAGE), 20.);
    }
    g.draw(IMAGE).unwrap()
}

#[test]
fn the_point_under_the_pinch_stays_there_and_a_resize_keeps_the_centre() {
    for n in [1, 2] {
        let mut g = open(n);
        g.apply(Grow, Some(IMAGE), 20.);
        assert!(g.draw(IMAGE).is_none());
        let initial = send(&mut g, &[pane(400., 300.)]);
        assert_eq!(
            (initial.left, initial.top, initial.width, initial.height),
            (0., 100., 400., 100.)
        );
        let at = point(px(800.), px(200.));
        let detail = send(&mut g, &[Pinch(at, 1.)]);
        assert_eq!(
            (detail.left, detail.top, detail.width, detail.height),
            (-300., 50., 800., 200.)
        );
        assert_eq!((300. - detail.left) / detail.width, 0.75);
        let resized = send(&mut g, &[pane(200., 150.)]);
        assert_eq!(
            (resized.left, resized.top, resized.factor),
            (-400., -25., 4.)
        );
        let edge = send(
            &mut g,
            &[
                Wheel(Started, -900., -500.),
                Wheel(Ended, -100., 0.),
                Arrow(Right, false),
            ],
        );
        assert_eq!((edge.left, edge.top, g.selected), (-600., -50., 0));
        let shifted = send(&mut g, &[Arrow(Left, false), Arrow(Up, true)]);
        assert_eq!((shifted.left, shifted.top), (-580., -30.));
        let reset = send(&mut g, &[Fit, Arrow(Right, true)]);
        assert_eq!(
            (reset.factor, reset.left, reset.top, g.selected),
            (1., 0., 50., 0)
        );
    }
}

#[test]
fn only_a_complete_sideways_swipe_in_fit_changes_selection() {
    let mut g = open(3);
    send(
        &mut g,
        &[
            pane(400., 300.),
            Wheel(Moved, -40., 0.),
            Wheel(Ended, 0., 0.),
            Wheel(Started, -20., 2.),
            Wheel(Cancelled, 0., 0.),
            Wheel(Ended, 0., 0.),
            Wheel(Started, -20., 2.),
            Leave,
            Wheel(Ended, 0., 0.),
            Wheel(Started, -20., 2.),
            Wheel(Ended, 0., 40.),
        ],
    );
    assert_eq!(g.selected, 0);
    send(
        &mut g,
        &[
            Wheel(Started, 0., 0.),
            Wheel(Moved, -10., 2.),
            Wheel(Ended, -10., 2.),
            Wheel(Ended, -10., 2.),
        ],
    );
    assert_eq!(g.selected, 1);
    let zoom = send(
        &mut g,
        &[
            Wheel(Started, -20., 0.),
            Grow,
            Wheel(Ended, 0., 0.),
            Wheel(Moved, 12., 0.),
        ],
    );
    assert_eq!((g.selected, zoom.left), (1, -188.));
    let next = send(&mut g, &[Select(Step::Next)]);
    assert_eq!((g.selected, next.factor), (2, 1.));
    let last = send(&mut g, &[Grow, Select(Step::Next)]);
    assert_eq!((g.selected, last.factor), (2, 2.));
    send(&mut g, &[Shrink, Arrow(Left, false)]);
    assert_eq!(g.selected, 1);
}

#[test]
fn dragging_takes_the_pointer_until_release_or_interruption() {
    let a = point(px(600.), px(200.));
    let b = point(px(660.), px(220.));
    for stop in [Release, Leave, pane(400., 300.), Pinch(b, 0.)] {
        let mut g = open(2);
        let d = send(
            &mut g,
            &[
                pane(400., 300.),
                Grow,
                Press(a),
                Wheel(Moved, 40., 40.),
                Drag(b),
                stop,
                Drag(a),
            ],
        );
        assert_eq!((d.left, d.top), (-140., 50.));
    }
    let mut g = open(2);
    let next = send(
        &mut g,
        &[
            pane(400., 300.),
            Grow,
            Press(a),
            Select(Step::Next),
            Grow,
            Drag(b),
        ],
    );
    assert_eq!((next.left, next.factor, g.selected), (-200., 2., 1));
}

#[test]
fn measurement_and_picture_are_both_needed_and_a_small_picture_grows() {
    let mut g = open(1);
    g.apply(pane(400., 300.), None, 20.);
    g.apply(Grow, None, 20.);
    assert!(!g.zoomed());
    let small = (40, 60);
    assert_eq!(g.draw(small).unwrap().width, 40.);
    g.apply(Grow, Some(small), 20.);
    let d = g.draw(small).unwrap();
    assert_eq!((d.width, d.height, d.left, d.top), (80., 120., 160., 90.));
    g.apply(pane(0., 0.), Some(small), 20.);
    assert!(g.draw(small).is_none());
}

#[test]
fn a_finger_carries_the_pages_and_their_grounds_and_one_that_turns_back_changes_nothing() {
    let mut g = open(3);
    send(
        &mut g,
        &[
            pane(400., 300.),
            Wheel(Started, -20., 2.),
            Wheel(Moved, -86., 0.),
        ],
    );
    assert_eq!(g.held(), Some(-106.));
    let lefts = [g.left(0), g.left(1), g.left(2)];
    assert_eq!(lefts, [Some(-106.), Some(318.), Some(742.)]);
    assert_eq!([g.covers(0), g.covers(1), g.covers(2)], [1., 0.25, 0.]);
    send(&mut g, &[Wheel(Moved, 30., 0.), Wheel(Ended, 0., 0.)]);
    assert_eq!((g.selected, g.held(), g.left(0)), (0, None, Some(0.)));
    assert_eq!([g.covers(0), g.covers(1)], [1., 0.]);
    send(&mut g, &[Wheel(Started, 60., 0.)]);
    assert_eq!(g.held(), None);
    send(
        &mut g,
        &[
            Wheel(Ended, 0., 0.),
            Wheel(Started, -60., 0.),
            Wheel(Ended, 0., 0.),
        ],
    );
    assert_eq!(
        (g.selected, g.left(0), g.left(1)),
        (1, Some(-424.), Some(0.))
    );
    assert_eq!([g.covers(0), g.covers(1), g.covers(2)], [1., 1., 0.]);
}
