//! What a huddle tells a person who does not see it, from the act or the block that caused it, and
//! that its controls stay in reach at large letters.
use view::Role;
use view::design;

use super::*;
use crate::shortcuts::{CAMERA, MICROPHONE};

fn told(line: &Line) -> Vec<String> {
    let mut said = Vec::new();
    walk(line.cx.root(), &mut |node| {
        let live = node.interactivity().filter(|node| node.aria.live.is_some());
        said.extend(live.and_then(|node| node.aria.label.as_ref().map(ToString::to_string)));
    });
    said
}

pub(super) fn is_told(line: &Line, words: &str) -> bool {
    told(line).iter().any(|said| said == words)
}

fn name(line: &Line, id: &str) -> Option<String> {
    let label = line.cx.interactivity(id).aria.label.as_ref();
    label.map(ToString::to_string)
}

fn said_at(line: &Line, place: &str) -> String {
    let said = line.cx.find(place).and_then(|told| told.children().first());
    let said = said.and_then(|said| said.interactivity());
    let label = said.and_then(|said| said.aria.label.as_ref());
    label.map(ToString::to_string).unwrap_or_default()
}

fn alone(touch: bool) -> Line {
    let mut line = line(touch);
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    line
}

#[test]
fn a_key_that_switches_a_device_says_what_it_did() {
    let mut line = alone(false);
    assert_eq!(name(&line, "huddle-mic").as_deref(), Some("Microphone"));
    for (key, said) in [
        ("m", "Muted"),
        ("m", "Unmuted"),
        ("v", "Camera off"),
        ("v", "Camera on"),
    ] {
        line.cx.simulate_key_down("huddle-room", key);
        line.cx.run_until_parked();
        assert!(is_told(&line, said), "{key}: {:?}", told(&line));
    }
}

#[test]
fn a_device_is_switched_by_the_key_the_person_gave_it_and_says_so() {
    let mut line = alone(false);
    let keys = |line: &Line| {
        let [room, mic] = ["huddle-room", "huddle-mic"].map(|id| &line.cx.interactivity(id).aria);
        (room.description.clone(), mic.keyshortcuts.clone())
    };
    let (room, mic) = keys(&line);
    assert_eq!(
        room.as_deref(),
        Some("M mutes you, Space lets you talk while you hold it, V turns your camera on and off")
    );
    assert_eq!(mic.as_deref(), Some("M"));
    line.cx.simulate_shortcut(MICROPHONE, &["ctrl-shift-u"]);
    line.cx.simulate_shortcut(CAMERA, &[]);
    line.cx.run_until_parked();
    let (room, mic) = keys(&line);
    assert_eq!(
        room.as_deref(),
        Some("Ctrl Shift U mutes you, Space lets you talk while you hold it")
    );
    assert_eq!(mic.as_deref(), Some("Ctrl Shift U"));
    line.cx.simulate_focus("huddle-room");
    for key in ["m", "v"] {
        line.cx.simulate_key_down("huddle-room", key);
    }
    line.cx.run_until_parked();
    assert!(!is_told(&line, "Muted") & !is_told(&line, "Camera off"));
    line.cx.simulate_key_down("huddle-room", "ctrl-shift-u");
    line.cx.run_until_parked();
    assert!(is_told(&line, "Muted"));
}

#[test]
fn who_comes_and_who_leaves_is_told_with_how_many_are_left() {
    for touch in [false, true] {
        let (mut line, tracks, key) = in_adas_call(touch);
        line.tell(&key, up());
        line.arrives(&tracks, ADA);
        assert!(
            is_told(&line, "ada joined, 2 in the huddle"),
            "{:?}",
            told(&line)
        );
        line.announce(&tracks, huddle::screen_track(ADA), ADA, true);
        assert!(is_told(&line, "ada is sharing their screen"));
        line.announce(&tracks, huddle::microphone_track(ADA), ADA, false);
        assert!(
            is_told(&line, "ada left, only you are here"),
            "{:?}",
            told(&line)
        );
    }
}

#[test]
fn a_way_to_the_node_found_again_brings_no_one_in_anew() {
    let (mut line, tracks, key) = in_adas_call(false);
    line.tell(&key, up());
    line.arrives(&tracks, ADA);
    line.arrives(&tracks, BO);
    tracks.refuse("live_unavailable", "the node was not reached");
    line.cx.run_until_parked();
    line.tell(&key, gone("live_unavailable"));
    line.tell(&key, up());
    line.arrives(&tracks, ADA);
    assert!(
        !is_told(&line, "ada joined, 2 in the huddle"),
        "{:?}",
        told(&line)
    );
}

#[test]
fn a_ring_is_told_at_once_and_its_buttons_name_who_rings() {
    let mut line = line(false);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME],
        },
    );
    let said = said_at(&line, "huddle-told-rings");
    assert!(said.starts_with("ada is calling"), "{said}");
    let mut alerts = 0;
    walk(line.cx.root(), &mut |node| {
        let role = node.interactivity().and_then(|node| node.role);
        alerts += usize::from(role == Some(Role::Alert));
    });
    assert_eq!(alerts, 1, "over whatever is being read, and once");
    for (id, called) in [
        (format!("huddle-answer-{ADAS}"), "Answer ada"),
        (format!("huddle-decline-{ADAS}"), "Decline ada"),
    ] {
        assert_eq!(name(&line, &id).as_deref(), Some(called));
    }
    line.cx.simulate_click(&format!("huddle-decline-{ADAS}"));
    line.cx.run_until_parked();
    assert!(is_told(&line, "Declined"), "{:?}", told(&line));
}

#[test]
fn everyone_who_knocks_is_told_and_so_is_letting_them_in() {
    let mut line = alone(false);
    line.cx.simulate_click("huddle-start");
    line.cx.run_until_parked();
    for who in [BO, ADA] {
        let knock = Op::Knock {
            call: MINTED.into(),
        };
        line.block(who, knock);
    }
    let said = said_at(&line, "huddle-told-knocks");
    assert!(said.ends_with("are asking to join"), "{said}");
    assert!(said.contains("ada") & said.contains("bo"), "{said}");
    let admit = format!("huddle-admit-{BO}");
    assert_eq!(name(&line, &admit).as_deref(), Some("Let in bo"));
    line.cx.simulate_click(&admit);
    line.cx.run_until_parked();
    assert!(is_told(&line, "bo let in"), "{:?}", told(&line));
}

#[test]
fn a_room_small_from_large_letters_keeps_every_control() {
    let mut line = alone(false);
    sized(&mut line, (449., 289.));
    assert!(line.cx.find("huddle-float-strip").is_none(), "no float");
    for id in [
        "huddle-mic",
        "huddle-camera",
        "huddle-invite",
        "huddle-count",
        "huddle-leave",
    ] {
        assert!(line.cx.find(id).is_some(), "{id}");
    }
    let wrap = |line: &Line| line.cx.style("huddle-bar").flex_wrap;
    assert!(wrap(&line).is_some(), "what does not fit goes under");
    sized(&mut line, (768., 500.));
    assert!(wrap(&line).is_none());
}

#[test]
fn a_phones_bar_wraps_once_its_press_boxes_do_not_fit() {
    let mut line = alone(true);
    let wrap = |line: &Line| line.cx.style("huddle-bar").flex_wrap;
    assert!(wrap(&line).is_none());
    sized(&mut line, (125., 271.));
    assert!(wrap(&line).is_some());
}

#[test]
fn a_phones_bar_stands_off_the_bottom_of_its_window() {
    let line = alone(true);
    assert!(line.cx.style("huddle-bar").padding.bottom.is_some());
}

#[test]
fn the_check_stacks_and_scrolls_so_that_join_stays_in_reach() {
    let mut line = line(false);
    let wide = line.cx.style("huddle-check").clone();
    assert!(wide.overflow.y.is_none());
    let settings = line.cx.style("huddle-settings");
    assert!(settings.overflow.y.is_some());
    sized(&mut line, (449., 289.));
    let stacked = line.cx.style("huddle-check");
    assert!(stacked.overflow.y.is_some());
    let picture = line.cx.style("huddle-preview").size.width;
    let block = crate::ui::f(design::space::BLOCK);
    assert_eq!(
        view::testing::drawn_px(picture),
        Some(449. - 2. * block),
        "the picture is as wide as the window lets it be"
    );
}

#[test]
fn whoever_calls_and_the_door_are_read_whole_at_large_letters() {
    let mut line = line(true);
    adas_alone(&mut line);
    line.route.send(format!("call/{ADAS}"));
    line.cx.run_until_parked();
    let door = line.cx.style("huddle-door-caller");
    assert_eq!(format!("{:?}", door.overflow.y), "Some(Scroll)");
    assert!(line.cx.find("huddle-ask").is_some());
}
