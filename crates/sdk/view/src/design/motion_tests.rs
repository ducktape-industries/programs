//! What answers a person moves once: a press, a mark that turns into another, a row that comes in.
use super::rolling::{ROLL, ROLL_STAGGER_MS};
use super::*;
use crate::wire;

const LOCK_OPENS: f32 = 0.05;
const SHACKLE_RISES: f32 = 3.5 / 24.;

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

fn entrances(node: &wire::Node) -> Vec<u32> {
    let enter = motion(node).and_then(|motion| motion.enter.as_ref());
    let own = enter.map(|leg| leg.timing.delay_ms);
    let within = node.children().iter().flat_map(entrances);
    own.into_iter().chain(within).collect()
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
        carried("ada"),
        gives(),
        eases(STROKE),
        eases(ROLL),
        clears_from(StyleRefinement::default(), LIT),
        changes(),
    ];
    for motion in once {
        assert!(motion.repeat.is_none());
    }
    let theme = Theme::light();
    for ladder in [&POINTER, &TOUCH] {
        for kind in [Kind::Primary, Kind::Outline, Kind::Danger, Kind::Quiet] {
            let (node, _) =
                drawn(|| button("save", "Save", ladder, &theme, |_, _, _| {}).kind(kind));
            assert!(!repeats(&node));
        }
    }
    let side = text::BODY;
    for on in [true, false] {
        assert!(!repeats(&drawn(|| struck_icon("mic", on, side)).0));
        assert!(!repeats(&drawn(|| tick(on, &theme)).0));
        assert!(!repeats(&drawn(|| radio(on, &theme)).0));
        let pair = || swapped_icon(icon("plus", side), icon("x", side), on, side);
        assert!(!repeats(&drawn(pair).0));
    }
    for (done, was) in [(4, Some(0.75)), (1, Some(0.5)), (2, None)] {
        let ring = || done_ring("done", done, 4, was, 18., &theme);
        assert!(!repeats(&drawn(ring).0));
    }
    assert!(!repeats(
        &drawn(|| rolling("tokens", "1,204", POINTER.title)).0
    ));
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
        let press = motion(plate).and_then(|motion| motion.press.as_ref());
        assert_eq!(press.map(|press| &press.timing), Some(&TAP));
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
fn a_locks_shackle_drops_shut_and_the_whole_lock_answers_as_it_lands() {
    let theme = Theme::light();
    let at = |share: f32| Some(gpui::relative(share).into());
    let looks = [
        (false, theme.muted, LOCK_OPENS, -SHACKLE_RISES),
        (true, theme.foreground, 0., 0.),
    ];
    for (closed, tone, inset, top) in looks {
        let (mark, styles) = drawn(|| closing_lock(closed, text::BODY, &theme));
        assert_eq!(glyphs(&mark), ["icons/lock.svg"; 3]);
        let whole = &mark.children()[0];
        let shackle = &whole.children()[2];
        assert_eq!(look(&mark, &styles).text.color, Some(tone));
        assert_eq!(look(whole, &styles).inset.top, at(inset));
        assert_eq!(look(shackle, &styles).inset.top, at(top));
        for (part, timing) in [(&mark, LATCH), (whole, KICK), (shackle, DROP)] {
            let moves = motion(part).expect("the lock closes in place");
            assert_eq!(moves.change, Some(timing));
            assert!(moves.enter.is_none(), "still when first shown");
        }
    }
    assert_eq!(KICK.delay_ms, DROP.duration_ms, "it answers the landing");
}

#[test]
fn a_tick_draws_its_check_from_nothing() {
    let theme = Theme::light();
    for (on, share, ground) in [(false, 0., theme.background), (true, 1., theme.primary)] {
        let (tick, styles) = drawn(|| tick(on, &theme));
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
        assert!(motion.moves.is_some() && motion.change.is_some());
        motion.enter.map(|enter| enter.timing.delay_ms)
    };
    assert_eq!(delay(None), None);
    assert_eq!(delay(Some(0)), Some(0));
    assert_eq!(delay(Some(2)), Some(2 * STAGGER_MS));
    assert_eq!(delay(Some(500)), Some(10 * STAGGER_MS));
}

fn linked(arriving: bool, ladder: &Ladder) -> wire::Node {
    linking(arriving, false, ladder).0
}

fn linking(arriving: bool, slim: bool, ladder: &Ladder) -> Drawn {
    let card = LinkCard {
        link: "duck://net-1/@ducktape-industries/task/7",
        label: Some("Mend the door"),
        caption: Some("Task · 7"),
        standing: None,
        unfolded: false,
        shows: LinkShows::Framed(|_| px(300.)),
        arriving,
        slim,
    };
    let theme = Theme::light();
    drawn(|| link_card("link", card, ladder, &theme, |_, _, _| {}, |_, _, _| {}))
}

fn keyed<'a>(node: &'a wire::Node, key: &str) -> Option<&'a wire::Node> {
    let within = || node.children().iter().find_map(|child| keyed(child, key));
    (node.key() == Some(key)).then_some(node).or_else(within)
}

#[test]
fn a_slim_link_card_stands_in_a_line_with_its_chevron_after_its_words() {
    for slim in [true, false] {
        let (node, styles) = linking(false, slim, &TOUCH);
        let card = keyed(&node, "link-card").expect("the card");
        let card_look = look(card, &styles);
        assert!(card_look.border_widths.left.is_some());
        assert!(card_look.background.is_none());
        let [first, last] = card.children()[0].children() else {
            panic!("its words and its chevron");
        };
        let (words, chevron) = match slim {
            true => (first, last),
            false => (last, first),
        };
        assert!(keyed(words, "link-open").is_some());
        assert!(keyed(chevron, "link-unfold").is_some());
    }
}

fn starts_after(node: &wire::Node) -> Vec<u32> {
    let enter = motion(node).and_then(|motion| motion.enter.as_ref());
    let own = enter.filter(|enter| !enter.joining);
    let below = node.children().iter().flat_map(starts_after);
    own.map(|enter| enter.timing.delay_ms)
        .into_iter()
        .chain(below)
        .collect()
}

#[test]
fn a_link_card_opens_under_a_message_that_comes_and_stands_under_one_that_was_read() {
    for ladder in [&POINTER, &TOUCH] {
        let comes = linked(true, ladder);
        let after = starts_after(&comes);
        assert!(
            after.len() > 2,
            "the box, its line and its words: {after:?}"
        );
        assert!(after.iter().all(|delay| *delay >= ARRIVE.duration_ms));
        assert!(!repeats(&comes));
        assert!(starts_after(&linked(false, ladder)).is_empty());
    }
}

#[test]
fn a_card_that_opened_has_room_for_a_line_led_by_a_face() {
    for ladder in [&POINTER, &TOUCH] {
        let title = ladder.body.line.unwrap_or(ladder.body.size);
        let led = title + TITLE_GAP + ladder.avatar_inline.side + space::XS * 2.;
        assert!(unfold::head_tallest(ladder).0 >= led.0);
    }
}

#[test]
fn a_ground_that_clears_is_painted_once_for_each_of_its_shades() {
    assert_eq!(LIT.curve.steps, Some(51), "a fifth of its tone");
    assert_eq!(a_step_a_shade(0.13).steps, Some(33));
}

#[test]
fn a_number_rolls_from_the_digit_that_stood_the_last_place_first() {
    let (number, styles) = drawn(|| rolling("tokens", "1,20", POINTER.title));
    let label = number
        .interactivity()
        .map(|number| number.aria.label.clone());
    assert_eq!(label, Some(Some("1,20".into())));
    let run = |place: &wire::Node| {
        let run = place.children().first()?.clone();
        let change = motion(&run)?.change.clone()?;
        assert!(motion(&run)?.enter.is_none(), "still when first shown");
        Some((look(&run, &styles).inset.top?, change.delay_ms))
    };
    let runs: Vec<_> = number.children().iter().filter_map(run).collect();
    let digit = |digit: f32| gpui::Length::from(gpui::relative(-digit));
    let last_first = [2, 1, 0].map(|after| after * ROLL_STAGGER_MS);
    assert_eq!(
        runs,
        [
            (digit(1.), last_first[0]),
            (digit(2.), last_first[1]),
            (digit(0.), last_first[2]),
        ]
    );
}

#[test]
fn the_first_digit_of_a_number_stands_against_the_next_one() {
    let sides = |value: &'static str| {
        let (number, styles) = drawn(|| rolling("answers", value, POINTER.caption));
        let side = |wheel: &wire::Node| look(wheel.children().first()?, &styles).text.text_align;
        number
            .children()
            .iter()
            .filter_map(side)
            .collect::<Vec<_>>()
    };
    let (against, amid) = (gpui::TextAlign::Right, gpui::TextAlign::Center);
    assert_eq!(sides("14"), [against, amid]);
    assert_eq!(sides("111"), [against, amid, amid]);
    assert_eq!(sides("7"), [amid]);
}

#[test]
fn a_line_that_takes_anothers_place_stands_as_tall_as_its_words() {
    let said = || {
        div()
            .id("said")
            .child("words long enough to go on to a second line")
    };
    let was = || Some(("what stood there".into(), 1));
    for before in [None, was()] {
        let is_rolled = before.is_some();
        let (line, styles) = drawn(|| rolled_line(said(), before, 0));
        let is_flex =
            |node: &wire::Node| look(node, &styles).display == div().flex().style().display;
        let window = &line.children()[0];
        assert!(
            is_flex(&line) && is_flex(window),
            "its way is told in its own heights"
        );
        let mut holds = vec![&line, window];
        if is_rolled {
            let run = &window.children()[0];
            let enter = motion(run).and_then(|motion| motion.enter.as_ref());
            assert!(enter.is_some(), "it comes from below");
            holds.push(run);
        }
        for held in holds {
            assert_eq!(look(held, &styles).size.height, None);
        }
    }
}

#[test]
fn a_name_is_at_the_head_of_its_page_as_soon_as_any_change_is_made() {
    let (held, _) = drawn(|| goes_on("room-1", "design"));
    let moves = motion(&held.children()[0]).and_then(|motion| motion.moves.as_ref());
    let moves = moves.expect("the words go on under their name");
    assert_eq!(moves.name.as_deref(), Some("room-1"));
    assert_eq!(moves.timing, CHANGE);
}

#[test]
fn a_face_goes_on_in_a_box_of_its_own_however_narrow_its_place() {
    let face = || div().size(rem(32.));
    let (held, styles) = drawn(|| lead(face_goes_on("member-7-face", face())));
    let named = &held.children()[0].children()[0];
    let moves = motion(named).and_then(|motion| motion.moves.as_ref());
    let moves = moves.expect("the face goes on under its name");
    assert_eq!(moves.name.as_deref(), Some("member-7-face"));
    assert!(!moves.line, "a face is no line of words");
    let look = look(named, &styles);
    assert_eq!((look.flex_shrink, look.min_size.width), (Some(0.), None));
}

#[test]
fn what_tells_of_work_under_way_is_moved_without_a_layout() {
    let theme = Theme::light();
    let ring = Ring {
        side: 12.,
        width: 2.,
    };
    let marks = [
        drawn(|| goes_round(ring, theme.highlight)),
        drawn(|| rimmed("thinks", div(), px(32.), Some(Rim::Thinks), &theme)),
        drawn(|| rimmed("runs", div(), px(32.), Some(Rim::Runs), &theme)),
    ];
    for (mark, styles) in marks {
        assert!(repeats(&mark));
        crate::testing::assert_repeats_paint(&mark, &styles);
    }
}

#[test]
fn a_ring_first_shown_stands_and_one_that_fills_closes_after_its_sweep() {
    let theme = Theme::light();
    let plays = |done, was| entrances(&drawn(|| done_ring("done", done, 4, was, 18., &theme)).0);
    assert!(plays(2, None).is_empty() && plays(4, None).is_empty());
    assert_eq!(plays(2, Some(0.25)), [0]);
    assert_eq!(plays(4, Some(0.75)), [0, 360, 360]);
}

#[test]
fn a_step_first_shown_done_stands_closed_and_one_that_ends_sweeps_on_and_then_closes() {
    let theme = Theme::light();
    let ends = |was| {
        let ring = || step("build", "passed", Step::Done, was, &POINTER, &theme);
        entrances(&drawn(ring).0)
    };
    assert!(ends(None).is_empty() && ends(Some(Step::Done)).is_empty());
    assert_eq!(ends(Some(Step::Waits)), [0, 180, 360, 360]);
    assert_eq!(ends(Some(Step::Going)), [0, 102, 360, 360]);
    let going = |was| drawn(|| step("build", "running", Step::Going, was, &POINTER, &theme)).0;
    assert!(repeats(&going(None)) && repeats(&going(Some(Step::Waits))));
}

#[test]
fn a_line_that_gives_way_rolls_out_as_the_next_rolls_in() {
    let line = rem(20.);
    let words = |id: &'static str| div().id(id).child(id);
    let (place, styles) = drawn(|| rolls("place", line, words("was"), words("now")));
    assert_eq!(look(&place, &styles).size.height, Some(line.into()));
    assert_eq!(
        look(&place, &styles).overflow.y,
        Some(gpui::Overflow::Hidden)
    );
    let entering = |node: &wire::Node| {
        let motion = motion(node).expect("it moves");
        let quiet = motion.exit.is_none() & motion.repeat.is_none();
        assert!(quiet, "once, and nothing is left behind");
        let enter = motion.enter.clone().expect("as it comes in");
        assert_eq!(enter.timing, super::rolls::ROLL);
        styles[enter.pose.style.expect("a look it comes from")].clone()
    };
    let held = &place.children()[0];
    assert_eq!(entering(held).inset.top, Some(Rems(0.).into()));
    assert_eq!(look(held, &styles).inset.top, Some(Rems(-line.0).into()));
    let ends = held.children().iter().map(|place| {
        let said = &place.children()[0];
        (entering(said).opacity, look(said, &styles).opacity)
    });
    let ends: Vec<_> = ends.collect();
    assert_eq!(ends, [(Some(1.), Some(0.)), (Some(0.), None)]);
}

#[test]
fn what_is_met_whole_is_not_seen_while_its_place_still_cuts_it() {
    const TALL_FORM: f32 = 210.;
    const ROOM_UNDER_ITS_BUTTONS: f32 = 9.;
    const BARELY_SEEN: f32 = 0.1;
    let enter = comes_once_open().enter.expect("it comes in");
    let faded = enter.pose.style.and_then(|style| style.opacity);
    assert!(enter.joining && faded == Some(0.));
    let starts = enter.timing.delay_ms;
    let seen = |ms: u32| share_gone(&enter.timing, ms.saturating_sub(starts) as f32);
    let unopened = |ms: u32| TALL_FORM * (1. - share_gone(&FOLD, ms as f32));
    let cut = (0..FOLD.duration_ms).filter(|ms| unopened(*ms) > ROOM_UNDER_ITS_BUTTONS);
    let seen_cut = cut.map(seen).fold(0., f32::max);
    assert!(seen_cut < BARELY_SEEN, "{seen_cut} of it is seen cut");
    assert!(starts + enter.timing.duration_ms <= FOLD.duration_ms);
}

#[test]
fn what_unfolds_in_a_place_that_unfolds_has_no_place_before_it_holds_something() {
    let stands = |holds: bool, has_held: bool| {
        let held = holds.then(|| div().child("words"));
        unfolded_within("told", held, has_held)
    };
    assert!(stands(false, false).is_none());
    for (holds, has_held) in [(true, false), (true, true), (false, true)] {
        let place = stands(holds, has_held).expect("it has a place");
        let (place, _) = drawn(|| place);
        let moves = motion(&place).expect("it opens by its height");
        let comes = moves.enter.as_ref().expect("and from nothing");
        assert!(comes.joining && moves.height == Some(FOLD));
        assert_eq!(place.children().len(), usize::from(holds));
    }
}

const SETTLED_DECAY: f32 = 7.;
const LEAST_CONTRAST_OF_A_MARK: f32 = 3.;

fn share_gone(timing: &wire::Timing, ms: f32) -> f32 {
    let t = (ms / timing.duration_ms as f32).min(1.);
    if t >= 1. {
        return 1.;
    }
    if timing.curve.steps == Some(1) {
        return 0.;
    }
    if let Some(damping) = timing.curve.spring_damping {
        let natural = SETTLED_DECAY / damping;
        let damped = natural * (1. - damping * damping).sqrt();
        let swings = (damped * t).cos() + damping * natural / damped * (damped * t).sin();
        return 1. - (-damping * natural * t).exp() * swings;
    }
    let [x1, y1, x2, y2] = timing.curve.bezier.expect("a curve of the kit's");
    let along = |a: f32, b: f32, s: f32| {
        let left = 1. - s;
        3. * left * left * s * a + 3. * left * s * s * b + s * s * s
    };
    let (mut low, mut high) = (0., 1.);
    for _ in 0..24 {
        let middle = (low + high) / 2.;
        match along(x1, x2, middle) < t {
            true => low = middle,
            false => high = middle,
        }
    }
    along(y1, y2, low)
}

fn between(from: crate::Hsla, to: crate::Hsla, share: f32) -> [f32; 3] {
    let (from, to) = (gpui::Rgba::from(from), gpui::Rgba::from(to));
    [(from.r, to.r), (from.g, to.g), (from.b, to.b)]
        .map(|(from, to)| (from + (to - from) * share).clamp(0., 1.))
}

fn contrast(one: [f32; 3], other: [f32; 3]) -> f32 {
    let light = |colour: [f32; 3]| {
        let [r, g, b] = colour.map(|part| match part <= 0.04045 {
            true => part / 12.92,
            false => ((part + 0.055) / 1.055).powf(2.4),
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
    };
    let (one, other) = (light(one), light(other));
    one.max(other) / one.min(other)
}

#[test]
fn a_mark_is_told_from_its_ground_at_every_moment_of_a_wake_and_of_a_sleep() {
    let press = |_: &crate::ClickEvent, _: &mut Window, _: &mut crate::App| {};
    for theme in [Theme::light(), Theme::dark()] {
        let [asleep, dim, awake] = [Woken::Asleep, Woken::Dim, Woken::Awake].map(|woken| {
            drawn(|| {
                let send = icon(SENDS, TOUCH.icon);
                icon_button("send", send, "Send", &TOUCH, &theme, press).filled(woken)
            })
        });
        let turns = [
            (&asleep, &awake),
            (&awake, &asleep),
            (&dim, &awake),
            (&awake, &dim),
        ];
        for ((was, was_styles), (now, styles)) in turns {
            let [ground, held] = [0, 1].map(|nth| {
                let (from, to) = (&was.children()[nth], &now.children()[nth]);
                let eased = motion(to).and_then(|motion| motion.change.as_ref());
                let looks = [look(from, was_styles), look(to, styles)].map(Clone::clone);
                (looks, eased.expect("it changes in its own time"))
            });
            let grounds = ground.0.map(|look| match look.background {
                Some(gpui::Fill::Color(colour)) => colour.as_solid().expect("one colour"),
                None => panic!("a button that wakes stands on a ground"),
            });
            let tones = held
                .0
                .map(|look| look.text.color.expect("a tone of its own"));
            for ms in 0..ground.1.duration_ms {
                let at = |[from, to]: [crate::Hsla; 2], timing| {
                    between(from, to, share_gone(timing, ms as f32))
                };
                let told = contrast(at(grounds, ground.1), at(tones, held.1));
                assert!(
                    told >= LEAST_CONTRAST_OF_A_MARK,
                    "{ms} ms on its way the mark reads at {told:.2} on its ground"
                );
            }
        }
    }
}

#[test]
fn a_room_is_kept_until_what_is_drawn_in_it_has_played() {
    let room = StyleRefinement::default().min_h(px(40.));
    let kept = keeps_its_room(room.clone(), SINK).enter.expect("a room");
    assert_eq!(kept.pose.style, Some(room));
    assert_eq!(kept.timing.delay_ms, SINK.delay_ms + SINK.duration_ms);
    assert!(kept.timing.duration_ms <= 1, "let go in one step");
}

#[test]
fn a_ground_over_what_is_read_says_so_and_goes_as_the_signs_under_it_come() {
    let (ground, _) = drawn(|| comes_whole("comes", Theme::light().background));
    let goes = motion(&ground).and_then(|motion| motion.enter.clone());
    let sign = shows_if_it_lasts().enter.expect("a sign waits");
    assert_eq!(goes.expect("it stands first").timing, sign.timing);
    let held = ground.interactivity().expect("it says it");
    assert!(held.aria.busy, "or the host gives it a wait of its own");
}

const TURNS: [&str; 2] = ["Create", "Creating"];

fn turning(busy: bool, ladder: &Ladder) -> Drawn {
    let theme = Theme::light();
    drawn(|| {
        button(
            "send",
            TURNS[usize::from(busy)],
            ladder,
            &theme,
            |_, _, _| {},
        )
        .turns(TURNS)
        .busy(busy)
    })
}

#[cfg(feature = "laid")]
#[test]
fn a_button_whose_words_stay_is_as_wide_while_its_press_is_under_way() {
    let theme = Theme::light();
    for ladder in [&POINTER, &TOUCH] {
        let wide = [false, true].map(|busy| {
            let (node, styles) = drawn(|| {
                let send = button("send", "Freeze as v1", ladder, &theme, |_, _, _| {});
                div().flex().child(send.busy(busy))
            });
            let laid = crate::testing::laid::laid(&node, &styles, 400.);
            laid.place("send").expect("a button").width()
        });
        assert_eq!(wide[0], wide[1]);
    }
}

fn goes_by_itself(node: &wire::Node) -> bool {
    let own = motion(node).is_some_and(|motion| motion.moves.is_some());
    own || node.children().iter().any(goes_by_itself)
}

#[test]
fn the_words_of_a_button_that_turns_go_where_the_button_is_laid_and_never_after_it() {
    for ladder in [&POINTER, &TOUCH] {
        for busy in [false, true] {
            assert!(!goes_by_itself(&turning(busy, ladder).0));
        }
    }
}

#[test]
fn a_button_that_turns_grows_to_the_word_it_says_by_the_room_each_word_has() {
    for ladder in [&POINTER, &TOUCH] {
        let sizes = [false, true].map(|busy| {
            let (node, styles) = turning(busy, ladder);
            let words = keyed(&node, "morphed").expect("the words that turn");
            let [_, ends] = words.children() else {
                panic!("the letters they share and the rest of each");
            };
            let [.., one, other] = ends.children() else {
                panic!("a room for each word");
            };
            let mark = keyed(&node, "busy-room").expect("the mark's room");
            for room in [one, other, mark] {
                let change = motion(room).and_then(|motion| motion.change.as_ref());
                assert_eq!(change, Some(&CHANGE), "all of it in one time");
            }
            let rooms = [one, other].map(|room| look(room, &styles).text.font_size);
            (rooms, width(mark, &styles))
        });
        let [([own, shut], no_mark), ([left, says], mark)] = sizes;
        assert_eq!(own, Some(ladder.label.size.into()));
        assert_eq!((own, shut), (says, left), "one opens as the other shuts");
        assert_ne!(own, shut);
        assert_ne!(no_mark, mark);
    }
}
