//! The paper is drawn on as a hand draws on it: down, across and up, all of it on the paper.
use super::large::{
    PAPER, at_the_start_of, beside, boxes, moves_to, on_the_paper, presses_at, presses_once_more_at,
};
use super::*;
use sketch_contract::Side;
use view::testing::laid::laid_within;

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
    cx.update(&editor, |v, _, _| {
        assert!(
            v.editor.selected.is_empty(),
            "nothing lies over the next line"
        );
    });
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

/// Two boxes, the second as far to the right of the first as a board of `boxes` has it.
fn two_boxes() -> (TestAppContext, Entity<Sketches>) {
    let (mut cx, editor) = beside(boxes(2));
    kept::go(&mut cx, "7");
    (cx, editor)
}

fn areas(cx: &mut TestAppContext, of: &Entity<Sketches>) -> Vec<Area> {
    cx.update(of, |v, _, _| {
        let scene = &v.editor.paper.scene;
        let boxes = scene.order.iter();
        let boxes = boxes.filter(|id| scene.objects[id].kind.anchor());
        boxes.filter_map(|id| scene.area(*id)).collect()
    })
}

fn arrows(cx: &mut TestAppContext, of: &Entity<Sketches>) -> Vec<[Value; 2]> {
    cx.update(of, |v, _, _| {
        let objects = v.editor.paper.scene.objects.values();
        let arrows = objects.filter(|object| object.kind == Kind::Arrow);
        let ends = arrows.map(|arrow| {
            [Field::Start, Field::End].map(|end| arrow.value(end).expect("an end").clone())
        });
        ends.collect()
    })
}

fn is_typing(cx: &TestAppContext, words: &str) {
    let focused = cx.focused().and_then(view::wire::Node::key);
    assert_eq!(focused, Some("label"), "the keys go there");
    assert_eq!(cx.field_text("label").as_deref(), Some(words));
}

/// The dot of a side of box 1, with the hand over that box.
fn dot_of_the_first(
    cx: &mut TestAppContext,
    of: &Entity<Sketches>,
    side: Side,
) -> view::Point<Pixels> {
    let inside = on_the_paper(cx, of, Point { x: 100, y: 60 });
    moves_to(cx, inside);
    let dots = cx.update(of, |v, _, _| v.editor.dots());
    assert_eq!(dots.len(), 4);
    let (_, [x, y]) = (dots.into_iter())
        .find(|(dot, _)| *dot == (1, side))
        .expect("a dot there");
    view::Point { x: px(x), y: px(y) }
}

#[test]
fn a_box_gets_the_room_its_words_need_about_its_middle_once_something_is_typed() {
    let (mut cx, editor) = beside(vec![]);
    takes(&mut cx, "r");
    drags(&mut cx, (300., 300.), (460., 360.));
    is_typing(&cx, "");
    let drawn = areas(&mut cx, &editor)[0];
    cx.simulate_bounds("typed-words", (300., 250.), (160., 120.));
    cx.run_until_parked();
    let shown = |cx: &mut TestAppContext| {
        cx.update(&editor, |v, _, _| {
            let made = v.editor.selected.first().copied();
            made.and_then(|made| v.editor.place(made))
        })
    };
    assert_eq!(shown(&mut cx), Some(drawn), "nothing is typed yet");
    cx.simulate_input("label", "Order comes in");
    let grown = shown(&mut cx).expect("the box");
    assert!(grown.height > drawn.height);
    let middle = |area: Area| area.origin.y + area.height as i32 / 2;
    assert!((middle(grown) - middle(drawn)).abs() <= 1);
    cx.simulate_key_down("label", "escape");
    cx.run_until_parked();
    assert_eq!(areas(&mut cx, &editor), [grown], "it stays so");
}

#[test]
fn a_press_that_shakes_makes_a_box_of_the_usual_size_that_is_typed_into_at_once() {
    let (mut cx, editor) = beside(vec![]);
    takes(&mut cx, "r");
    drags(&mut cx, (300., 300.), (302., 301.));
    let made = areas(&mut cx, &editor);
    let usual = Editor::default().default_size();
    assert_eq!([made[0].width, made[0].height], usual);
    is_typing(&cx, "");
    cx.simulate_input("label", "Order comes in");
    two_writers::press_the_paper(&mut cx);
    cx.update(&editor, |v, _, _| {
        let mut objects = v.editor.paper.scene.objects.values();
        assert_eq!(objects.next().expect("the box").text(), "Order comes in");
    });
}

#[test]
fn a_second_press_right_after_a_box_was_made_goes_on_typing_in_it() {
    let (mut cx, editor) = beside(vec![]);
    takes(&mut cx, "r");
    let at = view::Point {
        x: px(300.),
        y: px(300.),
    };
    presses_at(&mut cx, at);
    lifts_at(&mut cx, at);
    presses_once_more_at(&mut cx, at, 2);
    lifts_at(&mut cx, at);
    is_typing(&cx, "");
    assert_eq!(areas(&mut cx, &editor).len(), 1);
}

#[test]
fn a_box_drawn_round_others_is_not_typed_into_over_them() {
    let (mut cx, editor) = beside(boxes(1));
    kept::go(&mut cx, "7");
    takes(&mut cx, "r");
    let [from, to] = [(-20, -20), (240, 160)].map(|(x, y)| {
        let there = on_the_paper(&mut cx, &editor, Point { x, y });
        (there.x.into(), there.y.into())
    });
    drags(&mut cx, from, to);
    assert_eq!(areas(&mut cx, &editor).len(), 2);
    assert!(cx.find("label").is_none());
}

#[test]
fn a_dot_pressed_leads_on_to_a_box_of_the_same_size_that_is_typed_into() {
    let (mut cx, editor) = beside(boxes(1));
    kept::go(&mut cx, "7");
    let dot = dot_of_the_first(&mut cx, &editor, Side::Right);
    presses_at(&mut cx, dot);
    lifts_at(&mut cx, dot);
    let made = areas(&mut cx, &editor);
    let first = made[0];
    let origin = Point {
        x: first.corner().x + 4 * design::spacing::XL as i32,
        y: first.origin.y,
    };
    assert_eq!(made, [first, Area { origin, ..first }]);
    let next = cx.update(&editor, |v, _, _| *v.editor.selected.first().unwrap());
    let ends = [
        Value::Start(side(1, Side::Right)),
        Value::End(side(next, Side::Left)),
    ];
    assert_eq!(arrows(&mut cx, &editor), [ends]);
    is_typing(&cx, "");
    let dots = cx.update(&editor, |v, _, _| v.editor.dots());
    let sides: Vec<Side> = dots.iter().map(|((_, side), _)| *side).collect();
    assert_eq!(sides, [Side::Top, Side::Right, Side::Bottom], "no way back");
}

#[test]
fn a_dot_under_a_box_that_got_room_for_its_words_leads_on_while_they_are_typed() {
    let (mut cx, editor) = beside(vec![]);
    takes(&mut cx, "r");
    drags(&mut cx, (300., 300.), (460., 360.));
    cx.simulate_bounds("typed-words", (300., 250.), (160., 160.));
    cx.simulate_input("label", "Order comes in");
    cx.run_until_parked();
    let dots = cx.update(&editor, |v, _, _| v.editor.dots());
    let mut under = dots
        .into_iter()
        .filter(|((_, side), _)| *side == Side::Bottom);
    let (_, [x, y]) = under.next().expect("a dot there");
    let under = view::Point { x: px(x), y: px(y) };
    moves_to(&mut cx, under);
    presses_at(&mut cx, under);
    lifts_at(&mut cx, under);
    assert_eq!(areas(&mut cx, &editor).len(), 2);
    is_typing(&cx, "");
}

#[test]
fn a_dot_dragged_onto_a_box_joins_the_two_and_one_let_go_on_the_paper_makes_the_next() {
    let (mut cx, editor) = two_boxes();
    let stood = areas(&mut cx, &editor);
    let dot = dot_of_the_first(&mut cx, &editor, Side::Bottom);
    presses_at(&mut cx, dot);
    let over_the_second = on_the_paper(&mut cx, &editor, Point { x: 420, y: 60 });
    moves_to(&mut cx, over_the_second);
    lifts_at(&mut cx, over_the_second);
    assert_eq!(areas(&mut cx, &editor), stood);
    let joined = [
        Value::Start(side(1, Side::Bottom)),
        Value::End(side(2, Side::Left)),
    ];
    assert_eq!(arrows(&mut cx, &editor), [joined]);

    let dot = dot_of_the_first(&mut cx, &editor, Side::Bottom);
    presses_at(&mut cx, dot);
    let empty = on_the_paper(&mut cx, &editor, Point { x: 100, y: 340 });
    moves_to(&mut cx, empty);
    lifts_at(&mut cx, empty);
    let origin = Point { x: 0, y: 280 };
    let next = Area { origin, ..stood[0] };
    assert_eq!(areas(&mut cx, &editor), [stood[0], stood[1], next]);
    is_typing(&cx, "");
}

#[test]
fn a_box_is_let_go_in_line_with_the_one_beside_it_and_a_press_moves_nothing() {
    let (mut cx, editor) = two_boxes();
    let stood = areas(&mut cx, &editor);
    let edge = on_the_paper(&mut cx, &editor, Point { x: 320, y: 60 });
    for (by, lands) in [
        (Point { x: 2, y: 1 }, stood[1].origin),
        (Point { x: 40, y: 5 }, Point { x: 360, y: 0 }),
    ] {
        let to = Point { x: 320, y: 60 }.shift(by);
        let to = on_the_paper(&mut cx, &editor, to);
        presses_at(&mut cx, edge);
        moves_to(&mut cx, to);
        lifts_at(&mut cx, to);
        assert_eq!(areas(&mut cx, &editor)[1].origin, lands, "{by:?}");
    }
}

#[test]
fn an_arrow_let_go_inside_a_box_ends_at_the_side_it_comes_from() {
    let mut scene = scene::Scene::default();
    scene.apply(drawing());
    let (inside, from) = (Point { x: 110, y: 40 }, Point { x: 500, y: 60 });
    assert_eq!(scene.end_at(inside, from), side(1, Side::Right));
    let at_its_top = Point { x: 110, y: 4 };
    assert_eq!(scene.end_at(at_its_top, from), side(1, Side::Top));
}

#[test]
fn what_is_chosen_has_its_looks_beside_it_where_nothing_is_drawn() {
    let held = |id, y| painted(id, Kind::Rectangle, vec![at(0, y, 200, 120)], vec![]);
    for (other, is_over) in [(150, true), (-150, false)] {
        let (mut cx, editor) = beside(vec![held(1, 0), held(2, other)]);
        kept::go(&mut cx, "7");
        assert!(cx.find("looks").is_none(), "nothing is chosen");
        let edge = on_the_paper(&mut cx, &editor, Point { x: 0, y: 60 });
        presses_at(&mut cx, edge);
        lifts_at(&mut cx, edge);
        let laid = laid_within(cx.node("sketch"), cx.styles(), PAPER);
        let row = laid.place("looks").expect("the looks");
        let [top, bottom] = [0, 120].map(|y| {
            let there = on_the_paper(&mut cx, &editor, Point { x: 0, y });
            f32::from(there.y)
        });
        match is_over {
            true => assert!(row.bottom < top, "{row:?} over {top}"),
            false => assert!(row.top > bottom, "{row:?} under {bottom}"),
        }
    }
}
