//! What answers a person moves once: a press, a mark that turns into another, a row that comes in.
use super::*;
use crate::wire;

type Drawn = (wire::Node, wire::Styles);

fn drawn<E: crate::IntoElement>(element: impl FnOnce() -> E) -> Drawn {
    let (node, styles, _) = crate::testing::lower(|_: &mut Context<()>| element());
    (node, styles)
}

fn look<'a>(node: &wire::Node, styles: &'a wire::Styles) -> &'a StyleRefinement {
    &styles[node.style().expect("a styled node")]
}

fn motion(node: &wire::Node) -> Option<&wire::Motion> {
    node.interactivity()?.motion.as_deref()
}

fn repeats(node: &wire::Node) -> bool {
    let own = motion(node).is_some_and(|motion| motion.repeat.is_some());
    own || node.children().iter().any(repeats)
}

fn glyphs(node: &wire::Node) -> Vec<String> {
    match node {
        wire::Node::Svg {
            source: wire::SvgSource::Asset(path),
            ..
        } => vec![path.clone()],
        _ => node.children().iter().flat_map(glyphs).collect(),
    }
}

fn width(node: &wire::Node, styles: &wire::Styles) -> Option<gpui::Length> {
    look(node, styles).size.width
}

#[test]
fn nothing_that_answers_a_person_keeps_moving() {
    let once = [
        appears(),
        arrives(),
        arrives_from(22.),
        slides(),
        reorders(),
        appears_in_turn(Some(3), reorders()),
        gives(),
        eases(STROKE),
        sinks(),
        sinks_from(px(320.)),
        changes(),
    ];
    for motion in once {
        assert!(motion.repeat.is_none());
    }
    let theme = Theme::light();
    for ladder in [&POINTER, &TOUCH] {
        for kind in [Kind::Primary, Kind::Plain, Kind::Outline, Kind::Quiet] {
            let (node, _) =
                drawn(|| button("save", "Save", ladder, &theme, |_, _, _| {}).kind(kind));
            assert!(!repeats(&node));
        }
    }
    let side = text::BODY;
    for on in [true, false] {
        assert!(!repeats(&drawn(|| struck_icon("mic", on, side)).0));
        assert!(!repeats(&drawn(|| tick(on, side, side, &theme)).0));
        let pair = || swapped_icon(icon("plus", side), icon("x", side), on, side);
        assert!(!repeats(&drawn(pair).0));
    }
    for was in [None, Some(Step::Waits), Some(Step::Going)] {
        let ring = || step("build", "passed", Step::Done, was, &POINTER, &theme);
        assert!(!repeats(&drawn(ring).0));
    }
}

#[test]
fn a_press_moves_the_plate_and_never_the_buttons_bounds() {
    let theme = Theme::light();
    for (ladder, given) in [(&POINTER, GIVES), (&TOUCH, GIVES_TO_A_FINGER)] {
        let (button, styles) = drawn(|| button("save", "Save", ladder, &theme, |_, _, _| {}));
        assert!(motion(&button).is_none(), "the button stands still");
        let plate = &button.children()[0];
        assert_eq!(
            motion(plate).and_then(|motion| motion.press.clone()),
            Some(TAP)
        );
        let rests = look(plate, &styles).inset.top;
        let held = plate.interactivity().and_then(|plate| plate.active);
        let held = styles[held.expect("a look while held")].inset.top;
        assert_eq!(rests, Some((-HAIRLINE).into()));
        assert_eq!(held, Some((given - HAIRLINE).into()));
    }
}

#[test]
fn a_button_that_takes_no_press_does_not_give() {
    let theme = Theme::light();
    for ladder in [&POINTER, &TOUCH] {
        let (button, _) = drawn(|| {
            let save = button("save", "Save", ladder, &theme, |_, _, _| {});
            save.enabled(false)
        });
        let plate = button.children()[0].interactivity().expect("the plate");
        assert!(plate.active.is_none() && plate.hover.is_none());
    }
}

#[test]
fn a_swapped_icon_holds_both_glyphs_and_eases_between_them() {
    let side = text::BODY;
    for (swapped, seen) in [(false, [1., 0.]), (true, [0., 1.])] {
        let (pair, styles) =
            drawn(|| swapped_icon(icon("plus", side), icon("x", side), swapped, side));
        assert_eq!(glyphs(&pair), ["icons/plus.svg", "icons/x.svg"]);
        for (face, opacity) in pair.children().iter().zip(seen) {
            assert_eq!(look(face, &styles).opacity, Some(opacity));
            let moves = motion(face).expect("each glyph crosses");
            assert_eq!(moves.change, Some(CHANGE));
            assert!(moves.enter.is_none(), "still when first shown");
        }
    }
}

#[test]
fn a_struck_icon_is_wiped_from_one_glyph_to_the_other() {
    for (struck, shares) in [(false, [1., 0.]), (true, [0., 1.])] {
        let (mark, styles) = drawn(|| struck_icon("mic", struck, text::BODY));
        assert_eq!(glyphs(&mark), ["icons/mic.svg", "icons/mic-off.svg"]);
        for (half, share) in mark.children().iter().zip(shares) {
            assert_eq!(width(half, &styles), Some(gpui::relative(share).into()));
            let moves = motion(half).expect("each half is wiped");
            assert_eq!(moves.change, Some(STROKE));
            assert!(moves.enter.is_none(), "still when first shown");
        }
    }
}

#[test]
fn a_tick_draws_its_check_from_nothing() {
    let theme = Theme::light();
    for (on, share, ground) in [(false, 0., theme.background), (true, 1., theme.primary)] {
        let (tick, styles) = drawn(|| tick(on, rem(16.), rem(12.), &theme));
        assert_eq!(look(&tick, &styles).background, Some(ground.into()));
        let stroke = &tick.children()[0].children()[0];
        assert_eq!(glyphs(stroke), ["icons/check.svg"]);
        assert_eq!(width(stroke, &styles), Some(gpui::relative(share).into()));
        assert_eq!(
            motion(stroke).and_then(|motion| motion.change.clone()),
            Some(STROKE)
        );
    }
}

#[test]
fn a_row_comes_in_after_the_ones_before_it_and_no_batch_makes_the_last_wait_long() {
    let delay = |turn| {
        let motion = appears_in_turn(turn, reorders());
        assert!(motion.layout.is_some() && motion.change.is_some());
        motion.enter.map(|enter| enter.timing.delay_ms)
    };
    assert_eq!(delay(None), None);
    assert_eq!(delay(Some(0)), Some(0));
    assert_eq!(delay(Some(2)), Some(2 * STAGGER_MS));
    assert_eq!(delay(Some(500)), Some(10 * STAGGER_MS));
}

#[test]
fn a_step_first_shown_done_stands_closed_and_one_that_ends_sweeps_on_and_then_closes() {
    let theme = Theme::light();
    let entrances = |was| {
        fn of(node: &wire::Node, found: &mut Vec<u32>) {
            let enter = motion(node).and_then(|motion| motion.enter.as_ref());
            found.extend(enter.map(|leg| leg.timing.delay_ms));
            node.children().iter().for_each(|child| of(child, found));
        }
        let (ring, _) = drawn(|| step("build", "passed", Step::Done, was, &POINTER, &theme));
        let mut found = Vec::new();
        of(&ring, &mut found);
        found
    };
    assert!(entrances(None).is_empty() && entrances(Some(Step::Done)).is_empty());
    assert_eq!(entrances(Some(Step::Waits)), [0, 180, 360, 360]);
    assert_eq!(entrances(Some(Step::Going)), [0, 102, 360, 360]);
    let going = |was| drawn(|| step("build", "running", Step::Going, was, &POINTER, &theme)).0;
    assert!(repeats(&going(None)) && repeats(&going(Some(Step::Waits))));
}
