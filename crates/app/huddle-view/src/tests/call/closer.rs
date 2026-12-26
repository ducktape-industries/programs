//! A shared screen looked at closer: what two fingers, a wheel, two presses, a hand that carries
//! it and the keys make of where it lies, and that what is pointed at stays where it is meant.
use huddle_contract::pointing::{Mark, Spot};
use view::methods::LivePublishTrack;
use view::prelude::*;
use view::{Length, Modifiers, Point, ScrollDelta, ScrollSource, TouchPhase};

use super::pointing::{LAYER, at, moved, on_adas, pictured, pressed, released, told, watching};
use super::*;

const SHARED: &str = "huddle-shared-screen";
const SCREEN: &str = "huddle-screen-2";
const WHOLE: [f32; 4] = [0., 225., 800., 450.];
const FOUR_TIMES_ROUND_A_QUARTER: [f32; 4] = [-600., -112.5, 3200., 1800.];

fn pinch(line: &mut Line, phase: TouchPhase, position: Point<Pixels>, delta: f32) {
    let event = PinchEvent {
        position,
        delta,
        modifiers: Modifiers::default(),
        phase,
    };
    line.cx.simulate_pinch(SHARED, event);
    line.cx.run_until_parked();
}

fn four_times(line: &mut Line) {
    let quarter = at(300., 337.5);
    pinch(line, TouchPhase::Started, quarter, 0.);
    pinch(line, TouchPhase::Moved, quarter, 3.);
    pinch(line, TouchPhase::Ended, quarter, 0.);
}

fn scroll(line: &mut Line, delta: ScrollDelta, touch_phase: TouchPhase, modifiers: Modifiers) {
    let event = ScrollWheelEvent {
        position: at(300., 337.5),
        delta,
        modifiers,
        touch_phase,
        source: ScrollSource::Pointer,
    };
    line.cx.simulate_scroll_wheel(SHARED, event);
    line.cx.run_until_parked();
}

fn fingers(x: f32, y: f32) -> ScrollDelta {
    ScrollDelta::Pixels(at(x, y))
}

fn press(line: &mut Line, click_count: usize) {
    let event = MouseDownEvent {
        button: MouseButton::Left,
        position: at(300., 337.5),
        modifiers: Modifiers::default(),
        click_count,
        first_mouse: false,
    };
    line.cx.simulate_mouse_down(LAYER, event);
    line.cx.run_until_parked();
}

fn twice(line: &mut Line) {
    for count in [1, 2] {
        press(line, count);
        let up = MouseUpEvent {
            button: MouseButton::Left,
            position: at(300., 337.5),
            modifiers: Modifiers::default(),
            click_count: count,
        };
        line.cx.simulate_mouse_up(LAYER, up);
        line.cx.run_until_parked();
    }
}

fn dragged(line: &mut Line, x: f32, y: f32) {
    let event = MouseMoveEvent {
        position: at(x, y),
        pressed_button: Some(MouseButton::Right),
        modifiers: Modifiers::default(),
    };
    line.cx.simulate_mouse_move(LAYER, event);
    line.cx.run_until_parked();
}

fn pixels(length: Option<Length>) -> f32 {
    let Some(Length::Definite(length)) = length else {
        panic!("{length:?} is no length");
    };
    let side = gpui::AbsoluteLength::Pixels(px(0.));
    length.to_pixels(side, px(16.)).into()
}

fn lies(line: &Line) -> [f32; 4] {
    let style = line.cx.style(LAYER);
    let (inset, size) = (&style.inset, &style.size);
    [inset.left, inset.top, size.width, size.height].map(pixels)
}

fn is_whole(line: &Line) -> bool {
    let picture = line.cx.style(SCREEN);
    let fills = picture.size.width == Some(view::relative(1.).into());
    fills & (lies(line) == WHOLE)
}

fn times(line: &Line) -> f32 {
    lies(line)[2] / WHOLE[2]
}

#[test]
fn two_fingers_bring_what_is_under_them_closer_and_carry_it() {
    for touch in [false, true] {
        let (mut line, _tracks) = watching(touch);
        assert!(is_whole(&line));
        four_times(&mut line);
        assert_eq!(lies(&line), FOUR_TIMES_ROUND_A_QUARTER);
        let picture = line.cx.style(SCREEN);
        assert_eq!(pixels(picture.inset.left), FOUR_TIMES_ROUND_A_QUARTER[0]);
        assert_eq!(pixels(picture.size.height), FOUR_TIMES_ROUND_A_QUARTER[3]);

        pinch(&mut line, TouchPhase::Started, at(300., 300.), 0.);
        pinch(&mut line, TouchPhase::Moved, at(340., 310.), f32::EPSILON);
        let [left, top, ..] = lies(&line);
        assert_eq!([left.round(), top.round()], [-560., -103.]);
        pinch(&mut line, TouchPhase::Moved, at(700., 800.), 0.);
        assert_eq!(lies(&line)[0], left, "one finger lifted, the other told");
        pinch(&mut line, TouchPhase::Ended, at(700., 800.), 0.);

        pinch(&mut line, TouchPhase::Started, at(300., 300.), 0.);
        pinch(&mut line, TouchPhase::Moved, at(300., 300.), -0.9);
        assert!(is_whole(&line), "never smaller than whole");
    }
}

#[test]
fn a_wheel_zooms_and_two_fingers_on_a_trackpad_carry() {
    let (mut line, _tracks) = watching(false);
    let none = Modifiers::default();
    let notch = ScrollDelta::Lines(Point { x: 0., y: 3. });
    scroll(&mut line, notch, TouchPhase::Moved, none);
    let one = times(&line);
    assert!((1.1..1.4).contains(&one), "{one}");
    scroll(&mut line, fingers(0., 100.), TouchPhase::Moved, none);
    let two = times(&line);
    assert!(two > one, "a browser tells a wheel's turn in pixels");

    scroll(&mut line, fingers(0., 0.), TouchPhase::Started, none);
    let [left, ..] = lies(&line);
    scroll(&mut line, fingers(-30., 0.), TouchPhase::Moved, none);
    assert_eq!(times(&line), two);
    assert!((lies(&line)[0] - (left - 30.)).abs() < 0.01);

    for held in [
        Modifiers {
            control: true,
            ..none
        },
        Modifiers {
            platform: true,
            ..none
        },
    ] {
        let was = times(&line);
        scroll(&mut line, fingers(0., 10.), TouchPhase::Moved, held);
        assert!((times(&line) / was - 0.1_f32.exp()).abs() < 0.001);
    }
    let away = ScrollDelta::Lines(Point { x: 0., y: -300. });
    scroll(&mut line, away, TouchPhase::Moved, none);
    assert!(is_whole(&line));
}

#[test]
fn two_presses_look_closer_and_two_more_show_it_whole() {
    for touch in [false, true] {
        let (mut line, _tracks) = watching(touch);
        let _up = line.cx.host().stream::<LivePublishTrack>();
        twice(&mut line);
        assert_eq!(times(&line), 2.5);
        assert_eq!(lies(&line)[0], -300., "what was pressed stays there");
        assert!(line.cx.find("huddle-line-yours-2").is_none());
        twice(&mut line);
        assert!(is_whole(&line));
    }
}

#[test]
fn what_is_pointed_at_closer_is_told_where_it_is_on_the_picture() {
    let (mut line, _tracks) = watching(false);
    let _up = line.cx.host().stream::<LivePublishTrack>();
    four_times(&mut line);
    moved(&mut line, 300., 337.5);
    pressed(&mut line, 500., 450.);
    released(&mut line, LAYER, 500., 450.);
    let [quarter, meant] = [0.25, 0.3125].map(|share| Spot::at(share, share));
    let said: Vec<_> = told(&line).into_iter().map(|(_, said)| said).collect();
    assert_eq!(
        said,
        [
            on_adas(Mark::At(quarter)),
            on_adas(Mark::Drawn(vec![meant])),
            on_adas(Mark::At(meant)),
        ]
    );
    assert_eq!(
        lies(&line),
        FOUR_TIMES_ROUND_A_QUARTER,
        "drawing carries nothing"
    );
}

#[test]
fn what_you_point_at_follows_a_picture_that_moves_under_your_mouse() {
    let (mut line, _tracks) = watching(false);
    let _up = line.cx.host().stream::<LivePublishTrack>();
    four_times(&mut line);
    moved(&mut line, 300., 337.5);
    let none = Modifiers::default();
    scroll(&mut line, fingers(0., 0.), TouchPhase::Started, none);
    scroll(&mut line, fingers(-320., 0.), TouchPhase::Moved, none);
    let on = told(&line).pop().map(|(_, said)| said);
    assert_eq!(on, Some(on_adas(Mark::At(Spot::at(0.35, 0.25)))));
}

#[test]
fn the_right_button_carries_the_picture_and_what_you_point_at_stays() {
    let (mut line, _tracks) = watching(false);
    let _up = line.cx.host().stream::<LivePublishTrack>();
    dragged(&mut line, 300., 337.5);
    dragged(&mut line, 340., 337.5);
    assert!(is_whole(&line));
    four_times(&mut line);
    moved(&mut line, 300., 337.5);
    let said = told(&line).len();
    dragged(&mut line, 300., 337.5);
    dragged(&mut line, 340., 347.5);
    assert_eq!(lies(&line)[..2], [-560., -102.5]);
    assert_eq!(told(&line).len(), said, "the same place under it");
    moved(&mut line, 300., 337.5);
    dragged(&mut line, 500., 337.5);
    assert_eq!(lies(&line)[..2], [-560., -102.5], "let go of");
}

#[test]
fn keys_look_closer_and_the_picture_follows_your_pointer() {
    let (mut line, _tracks) = watching(false);
    let _up = line.cx.host().stream::<LivePublishTrack>();
    line.cx.simulate_focus(LAYER);
    let press = |line: &mut Line, key: &str| {
        line.cx.simulate_key_down(LAYER, key);
        line.cx.run_until_parked();
    };
    press(&mut line, "shift-=");
    assert_eq!(times(&line), 2.);
    assert!(super::heard::is_told(&line, "Zoom 200%"));
    press(&mut line, "ctrl-=");
    assert_eq!(times(&line), 2., "the app's own");
    press(&mut line, "+");
    assert_eq!(lies(&line)[0], -1200., "round the middle");
    for _ in 0..40 {
        press(&mut line, "shift-right");
    }
    let [left, _, width, _] = lies(&line);
    assert_eq!(left, 800. - width, "to the picture's edge");
    let last = told(&line).pop().map(|(_, said)| said.mark);
    let Some(Mark::At(spot)) = last else {
        panic!("{last:?}")
    };
    assert_eq!(spot.shares().0, 1.);
    press(&mut line, "-");
    assert_eq!(times(&line), 2.);
    press(&mut line, "0");
    assert!(is_whole(&line));
    assert!(super::heard::is_told(&line, "Zoom 100%"));
}

#[test]
fn a_picture_in_fewer_pixels_stays_as_it_was_and_a_screen_shared_anew_starts_whole() {
    let (mut line, tracks) = watching(false);
    four_times(&mut line);
    line.tell(SCREEN, up());
    line.tell(SCREEN, pictured());
    assert_eq!(
        lies(&line),
        FOUR_TIMES_ROUND_A_QUARTER,
        "the same picture, told again"
    );
    for picture in [[1280, 720], [960, 540], [1600, 900]] {
        let slower = MediaState {
            picture: Some(picture),
            ..up()
        };
        line.tell(SCREEN, slower);
        let now = lies(&line);
        let apart = now.iter().zip(FOUR_TIMES_ROUND_A_QUARTER);
        let furthest = apart.map(|(now, was)| (now - was).abs()).fold(0., f32::max);
        assert!(furthest < 0.01, "{picture:?} {now:?}");
    }

    line.announce(&tracks, huddle::screen_track(ADA), ADA, false);
    line.announce(&tracks, huddle::screen_track(ADA), ADA, true);
    line.tell(SCREEN, pictured());
    assert!(is_whole(&line));
}

#[test]
fn a_window_of_another_size_keeps_how_close_you_look() {
    let (mut line, _tracks) = watching(true);
    four_times(&mut line);
    line.cx
        .simulate_bounds("huddle-picture-at", (0., 0.), (900., 400.));
    line.cx.run_until_parked();
    assert_eq!(lies(&line)[2..], FOUR_TIMES_ROUND_A_QUARTER[2..]);
}

#[test]
fn closer_nothing_of_yours_lies_over_the_picture_but_what_is_wrong_with_it() {
    for touch in [false, true] {
        let (mut line, _tracks) = watching(touch);
        let edge = |line: &Line| line.cx.style("huddle-tile-you").border_color;
        assert!(line.cx.has_text("ada's screen"));
        assert!(edge(&line).is_some());
        four_times(&mut line);
        assert!(!line.cx.has_text("ada's screen"));
        assert!(edge(&line).is_none());
        assert!(line.cx.find(&mic(&line)).is_some(), "still sent");
        let lost = MediaState {
            status: MediaStatus::Gone,
            ..pictured()
        };
        line.tell(SCREEN, lost);
        assert!(!is_whole(&line));
        let said = line.cx.texts().join(" ");
        assert!(said.contains("ada's screen"), "{said}");
    }
}

#[test]
fn a_finger_carries_the_picture_only_while_it_is_closer() {
    let (mut line, _tracks) = watching(true);
    let scrolls = |line: &Line| line.cx.interactivity(SHARED).on_scroll_wheel.is_some();
    assert!(!scrolls(&line), "the swipe back is the phone's");
    four_times(&mut line);
    scroll(
        &mut line,
        fingers(0., -50.),
        TouchPhase::Moved,
        Modifiers::default(),
    );
    assert_eq!(lies(&line)[..2], [-600., -162.5]);
    twice(&mut line);
    assert!(!scrolls(&line));
}
