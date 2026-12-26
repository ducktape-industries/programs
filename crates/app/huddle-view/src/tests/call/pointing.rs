//! A hand over a shared screen: what yours tells the others, as its track carries it, and what
//! theirs draws over the picture.
use huddle_contract::pointing::{Mark, Pointed, Spot};
use view::methods::{
    LiveItem, LivePublishTrack, LiveSend, LiveSendObject, LiveSubscribeTrack, Publishing,
};
use view::prelude::*;
use view::{MouseUpEvent, Point};

use super::*;

pub(super) const LAYER: &str = "huddle-pointed-at";

pub(super) fn watching(touch: bool) -> (Line, StreamSender<LiveTracks>) {
    let mut line = line(touch);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME, BO],
        },
    );
    let answer = match touch {
        true => "huddle-answer".to_owned(),
        false => format!("huddle-answer-{ADAS}"),
    };
    line.cx.simulate_click(&answer);
    line.cx.run_until_parked();
    let tracks = line.tracks();
    line.arrives(&tracks, ADA);
    line.arrives(&tracks, BO);
    line.announce(&tracks, huddle::screen_track(ADA), ADA, true);
    line.tell("huddle-screen-2", pictured());
    line.cx
        .simulate_bounds("huddle-picture-at", (100., 0.), (800., 900.));
    line.cx.run_until_parked();
    (line, tracks)
}

pub(super) fn pictured() -> MediaState {
    MediaState {
        picture: Some([1600, 900]),
        ..up()
    }
}

pub(super) fn at(x: f32, y: f32) -> Point<Pixels> {
    Point { x: px(x), y: px(y) }
}

pub(super) fn moved(line: &mut Line, x: f32, y: f32) {
    let event = MouseMoveEvent {
        position: at(x, y),
        pressed_button: None,
        modifiers: Default::default(),
    };
    line.cx.simulate_mouse_move(LAYER, event);
    line.cx.run_until_parked();
}

pub(super) fn pressed(line: &mut Line, x: f32, y: f32) {
    let event = MouseDownEvent {
        button: MouseButton::Left,
        position: at(x, y),
        modifiers: Default::default(),
        click_count: 1,
        first_mouse: false,
    };
    line.cx.simulate_mouse_down(LAYER, event);
    line.cx.run_until_parked();
}

pub(super) fn released(line: &mut Line, over: &str, x: f32, y: f32) {
    let event = MouseUpEvent {
        button: MouseButton::Left,
        position: at(x, y),
        modifiers: Default::default(),
        click_count: 1,
    };
    line.cx.simulate_mouse_up(over, event);
    line.cx.run_until_parked();
}

pub(super) fn told(line: &Line) -> Vec<(u64, Pointed)> {
    let sent: Vec<LiveSend> = line.cx.host().requests::<LiveSendObject>();
    sent.into_iter()
        .filter(|sent| !sent.end)
        .map(|sent| {
            assert_eq!(sent.track.name, huddle::point_track(ME));
            (sent.group, borsh::from_slice(&sent.body).unwrap())
        })
        .collect()
}

pub(super) fn on_adas(mark: Mark) -> Pointed {
    Pointed { screen: ADA, mark }
}

fn hears(group: u64, pointed: Pointed) -> LiveItem {
    LiveItem::Object {
        group,
        object: 0,
        body: borsh::to_vec(&pointed).unwrap(),
    }
}

#[test]
fn a_pointer_over_a_shared_picture_is_told_as_a_share_of_it() {
    let (mut line, _tracks) = watching(false);
    let _up = line.cx.host().stream::<LivePublishTrack>();
    assert!(told(&line).is_empty(), "nothing before the first move");
    moved(&mut line, 300., 337.5);
    moved(&mut line, 300., 337.5);
    moved(&mut line, 700., 562.5);
    assert_eq!(
        told(&line),
        [
            (1, on_adas(Mark::At(Spot::at(0.25, 0.25)))),
            (1, on_adas(Mark::At(Spot::at(0.75, 0.75)))),
        ],
        "one group, and nothing for a move that went nowhere"
    );
    line.cx.simulate_hover(LAYER, false);
    assert_eq!(told(&line).last(), Some(&(2, on_adas(Mark::Away))));
    line.cx.simulate_hover(LAYER, false);
    assert_eq!(told(&line).len(), 3, "gone once");
}

#[test]
fn whoever_comes_in_hears_no_long_walk_of_a_pointer() {
    let (mut line, _tracks) = watching(false);
    let _up = line.cx.host().stream::<LivePublishTrack>();
    for x in 0..101 {
        moved(&mut line, 100. + x as f32, 300.);
    }
    let told = told(&line);
    let in_group = |group: u64| told.iter().filter(|(at, _)| *at == group).count();
    assert_eq!([1, 2, 3].map(in_group), [50, 50, 1]);
}

#[test]
fn a_line_is_one_group_and_the_pointer_after_it_another() {
    let (mut line, _tracks) = watching(false);
    let up = line.cx.host().stream::<LivePublishTrack>();
    moved(&mut line, 100., 225.);
    pressed(&mut line, 300., 337.5);
    assert!(line.cx.find("huddle-line-yours-1").is_some());
    moved(&mut line, 500., 337.5);
    up.send(Publishing::Cut { group: 2 });
    line.cx.run_until_parked();
    released(&mut line, LAYER, 500., 337.5);
    let [first, second] = [Spot::at(0.25, 0.25), Spot::at(0.5, 0.25)];
    assert_eq!(
        told(&line),
        [
            (1, on_adas(Mark::At(Spot::at(0., 0.)))),
            (2, on_adas(Mark::Drawn(vec![first]))),
            (2, on_adas(Mark::Drawn(vec![second]))),
            (3, on_adas(Mark::Drawn(vec![first, second]))),
            (4, on_adas(Mark::At(second))),
        ],
        "a cut group is said whole again"
    );
    assert!(line.cx.find("huddle-line-yours-1").is_none(), "it fades");
}

#[test]
fn a_line_that_ends_off_the_picture_leaves_no_pointer() {
    let (mut line, _tracks) = watching(false);
    let _up = line.cx.host().stream::<LivePublishTrack>();
    pressed(&mut line, 300., 337.5);
    line.cx.simulate_hover(LAYER, false);
    assert_eq!(told(&line).len(), 1, "still drawing");
    released(&mut line, "huddle-leave", 10., 10.);
    assert_eq!(told(&line).last(), Some(&(2, on_adas(Mark::Away))));
}

#[test]
fn a_track_not_granted_yet_asks_for_the_row_and_a_refused_one_says_no_more() {
    let (mut line, _tracks) = watching(false);
    let up = line.cx.host().stream::<LivePublishTrack>();
    line.tell(&mic(&line), super::up());
    moved(&mut line, 300., 337.5);
    let asked = line.joins();
    up.send(Publishing::Waiting);
    line.cx.run_until_parked();
    assert_eq!(line.joins(), asked + 1, "a row written before pointing was");
    up.refuse("duplicate_track", "published from another window");
    line.cx.run_until_parked();
    let said = told(&line).len();
    moved(&mut line, 500., 337.5);
    pressed(&mut line, 500., 337.5);
    assert_eq!(told(&line).len(), said);
    assert_eq!(line.cx.host().requests::<LivePublishTrack>().len(), 1);
    assert!(line.cx.find("huddle-line-yours-1").is_none());
}

#[test]
fn a_new_listener_and_a_track_that_waited_hear_the_line_whole() {
    let (mut line, _tracks) = watching(false);
    let track = line.cx.host().stream::<LivePublishTrack>();
    pressed(&mut line, 300., 337.5);
    moved(&mut line, 500., 337.5);
    let [first, second] = [Spot::at(0.25, 0.25), Spot::at(0.5, 0.25)];
    let whole = |group: u64| (group, on_adas(Mark::Drawn(vec![first, second])));
    let mut hears = |said: Publishing| {
        track.send(said);
        line.cx.run_until_parked();
        told(&line)
    };
    assert_eq!(hears(Publishing::Subscribers(2)).last(), Some(&whole(2)));
    assert_eq!(hears(Publishing::Subscribers(1)).len(), 3, "one left");
    assert_eq!(hears(Publishing::Waiting).len(), 3, "no one to tell");
    assert_eq!(hears(Publishing::Subscribers(1)).last(), Some(&whole(3)));
}

#[test]
fn a_list_lost_with_the_way_forgets_every_hand_and_yours_points_again() {
    let (mut line, tracks) = watching(false);
    let bo = line.cx.host().stream::<LiveSubscribeTrack>();
    line.announce(&tracks, huddle::point_track(BO), BO, true);
    bo.send(hears(1, on_adas(Mark::At(Spot::at(0.5, 0.5)))));
    let pointer = format!("huddle-pointer-{BO}");
    line.cx.run_until_parked();
    assert!(line.cx.find(&pointer).is_some());
    let own = line.cx.host().stream::<LivePublishTrack>();
    moved(&mut line, 300., 337.5);
    own.refuse("live_unavailable", "the node was not reached");
    tracks.refuse("live_unavailable", "the node was not reached");
    line.cx.run_until_parked();
    assert!(line.cx.find(LAYER).is_none(), "no screen is known");

    line.tell(&mic(&line), super::up());
    line.arrives(&tracks, ADA);
    line.announce(&tracks, huddle::screen_track(ADA), ADA, true);
    line.tell("huddle-screen-2", pictured());
    assert!(line.cx.find(&pointer).is_none(), "until he points again");
    let said = told(&line).len();
    moved(&mut line, 700., 562.5);
    assert_eq!(told(&line).len(), said + 1);
}

#[test]
fn an_app_that_does_not_say_how_large_the_picture_is_shows_no_pointing() {
    let (mut line, _tracks) = watching(false);
    line.tell("huddle-screen-2", up());
    assert!(line.cx.find(LAYER).is_none());
}

#[test]
fn what_someone_points_at_shows_over_the_screen_they_name() {
    let (mut line, tracks) = watching(false);
    let bo = line.cx.host().stream::<LiveSubscribeTrack>();
    line.announce(&tracks, huddle::point_track(BO), BO, true);
    let pointer = format!("huddle-pointer-{BO}");
    let hear = |line: &mut Line, group: u64, pointed: Pointed| {
        bo.send(hears(group, pointed));
        line.cx.run_until_parked();
    };
    hear(&mut line, 3, on_adas(Mark::At(Spot::at(0.5, 0.25))));
    assert!(line.cx.find(&pointer).is_some());
    assert!(line.cx.has_text("bo"), "{:?}", line.cx.texts());
    let place = line.cx.style(&pointer).inset.clone();
    assert_eq!(
        place.top,
        Some(view::relative(Spot::at(0.5, 0.25).shares().1).into())
    );

    hear(&mut line, 2, on_adas(Mark::Away));
    assert!(
        line.cx.find(&pointer).is_some(),
        "an older group, come late"
    );

    hear(&mut line, 4, on_adas(Mark::Drawn(vec![Spot::at(0., 0.)])));
    hear(&mut line, 4, on_adas(Mark::Drawn(vec![Spot::at(1., 1.)])));
    assert!(line.cx.find("huddle-line-3-4").is_some());
    hear(&mut line, 5, on_adas(Mark::At(Spot::at(1., 1.))));
    assert!(line.cx.find("huddle-line-3-4").is_none());
    assert!(line.cx.find(&pointer).is_some());

    let elsewhere = Pointed {
        screen: ME,
        mark: Mark::At(Spot::at(0., 0.)),
    };
    hear(&mut line, 6, elsewhere);
    assert!(line.cx.find(&pointer).is_none(), "on a screen not shown");

    hear(&mut line, 7, on_adas(Mark::At(Spot::at(0., 0.))));
    line.announce(&tracks, huddle::point_track(BO), BO, false);
    assert!(line.cx.find(&pointer).is_none(), "their track ended");
}

#[test]
fn over_your_own_screen_you_see_the_others_point_and_tell_nothing() {
    let (mut line, tracks) = watching(false);
    line.announce(&tracks, huddle::screen_track(ADA), ADA, false);
    line.cx.simulate_click("huddle-share");
    line.cx.run_until_parked();
    line.tell("huddle-own-screen", pictured());
    line.cx
        .simulate_bounds("huddle-picture-at", (0., 0.), (800., 450.));
    line.cx.run_until_parked();
    let ada = line.cx.host().stream::<LiveSubscribeTrack>();
    line.announce(&tracks, huddle::point_track(ADA), ADA, true);
    ada.send(hears(
        1,
        Pointed {
            screen: ME,
            mark: Mark::At(Spot::at(0.5, 0.5)),
        },
    ));
    line.cx.run_until_parked();
    assert!(line.cx.find("huddle-pointer-2").is_some());
    let layer = line.cx.interactivity(LAYER);
    assert!(layer.on_mouse_move.is_none() && layer.on_mouse_down.is_none());
}

#[test]
fn a_finger_held_down_draws_and_a_moving_one_does_not() {
    let (mut line, _tracks) = watching(true);
    let _up = line.cx.host().stream::<LivePublishTrack>();
    moved(&mut line, 300., 337.5);
    assert!(told(&line).is_empty(), "a finger only passing");
    line.cx.simulate_aux_click(LAYER);
    moved(&mut line, 500., 450.);
    assert!(line.cx.find("huddle-line-yours-1").is_some());
    released(&mut line, LAYER, 500., 450.);
    assert_eq!(
        told(&line).last(),
        Some(&(2, on_adas(Mark::Away))),
        "a lifted finger points at nothing"
    );
    line.cx.simulate_aux_click(LAYER);
    line.cx.simulate_press_cancel(LAYER);
    assert_eq!(told(&line).last(), Some(&(4, on_adas(Mark::Away))));
    assert!(line.cx.find("huddle-line-yours-2").is_none());
}

#[test]
fn arrow_keys_point_and_space_draws_where_no_hand_holds_a_mouse() {
    let (mut line, _tracks) = watching(false);
    let _up = line.cx.host().stream::<LivePublishTrack>();
    line.cx.simulate_focus(LAYER);
    let press = |line: &mut Line, key: &str| {
        line.cx.simulate_key_down(LAYER, key);
        line.cx.run_until_parked();
    };
    let last = |line: &Line| told(line).pop().map(|(_, pointed)| pointed);
    let yours = format!("huddle-pointer-{ME}");
    press(&mut line, "right");
    let right = Spot::at(0.52, 0.5);
    assert_eq!(last(&line), Some(on_adas(Mark::At(right))));
    assert!(
        line.cx.find(&yours).is_some(),
        "no cursor of the system's shows it"
    );
    press(&mut line, "space");
    assert_eq!(last(&line), Some(on_adas(Mark::Drawn(vec![right]))));
    assert!(super::heard::is_told(&line, "Drawing"));
    press(&mut line, "shift-down");
    let (across, down) = right.shares();
    let low = Spot::at(across, down + 0.1);
    assert_eq!(last(&line), Some(on_adas(Mark::Drawn(vec![low]))));
    press(&mut line, "space");
    assert_eq!(last(&line), Some(on_adas(Mark::At(low))));
    assert!(super::heard::is_told(&line, "Line drawn"));
    press(&mut line, "escape");
    assert_eq!(last(&line), Some(on_adas(Mark::Away)));
    assert!(line.cx.find(&yours).is_none());
    press(&mut line, "left");
    moved(&mut line, 300., 337.5);
    assert!(line.cx.find(&yours).is_none(), "the mouse shows its own");
}
