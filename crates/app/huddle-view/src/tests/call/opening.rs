//! What stands on the way into a call, into its small window and out of it again: no screen the
//! person did not ask for, and nothing that jumps as an answer lands.
use view::methods::{HostFloat, HostPlacement, Placement};

use super::*;
use crate::tests::disabled;

fn browsing(line: &mut Line) {
    line.cx
        .update(&line.view, |view, _, cx| view.leave_room(cx));
    line.cx.run_until_parked();
}

fn joined_in_the_lobby(line: &mut Line) {
    line.route.send("place/lobby".into());
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
}

fn is_offered_again(line: &Line) -> bool {
    line.cx.find(&format!("huddle-return-{MINTED}")).is_some()
}

#[test]
fn a_link_on_its_way_into_a_call_draws_no_huddles_to_browse() {
    for touch in [false, true] {
        let mut line = line(touch);
        browsing(&mut line);
        assert!(line.cx.find("huddle-check-private").is_some());
        line.cx.host().never::<Ask<Calls>>();
        line.route.send("place/lobby".into());
        line.cx.run_until_parked();
        assert!(line.cx.find("huddle-check-private").is_none());
        assert!(line.cx.has_text("Opening the huddle"));
        answers(&line.cx, &line.chain, &line.now);
        line.cx.host().answer_held::<Ask<Calls>>();
        line.cx.run_until_parked();
        assert!(line.cx.find("huddle-join").is_some());
        assert!(!line.cx.has_text("Opening the huddle"));
    }
}

#[test]
fn a_link_on_its_way_into_a_call_is_left_for_the_huddles_to_browse() {
    let mut line = line(false);
    browsing(&mut line);
    line.cx.host().never::<Ask<Calls>>();
    line.route.send("place/lobby".into());
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-head-back");
    line.cx.run_until_parked();
    assert!(line.cx.find("huddle-check-private").is_some());
}

#[test]
fn a_call_left_by_its_link_while_on_the_way_into_it_is_not_said_to_open() {
    let mut line = line(false);
    browsing(&mut line);
    line.cx.host().never::<Ask<Calls>>();
    line.route.send(format!("call/{ADAS}"));
    line.cx.run_until_parked();
    assert!(line.cx.has_text("Opening the huddle"));
    line.route.send(format!("call/{ADAS}/leave"));
    line.cx.run_until_parked();
    assert!(!line.cx.has_text("Opening the huddle"));
    assert!(line.cx.find("huddle-check-private").is_some());
}

#[test]
fn a_huddle_you_left_is_not_offered_again_while_the_leave_is_on_its_way() {
    let mut line = line(false);
    joined_in_the_lobby(&mut line);
    line.cx.host().never::<Submit<Calls>>();
    line.cx.simulate_click("huddle-leave");
    line.wrote();
    assert!(line.cx.find("huddle-check-private").is_some());
    assert!(!is_offered_again(&line), "{:?}", line.cx.texts());
    line.block(
        ME,
        Op::Leave {
            call: MINTED.into(),
        },
    );
    assert!(!is_offered_again(&line), "{:?}", line.cx.texts());
    line.cx
        .host()
        .handle::<Submit<Calls>>(|_| Ok(view::testing::applied(Vec::new())));
    line.cx.host().answer_held::<Submit<Calls>>();
    line.cx.run_until_parked();
    assert!(!is_offered_again(&line), "{:?}", line.cx.texts());
}

#[test]
fn a_huddle_whose_leave_never_went_is_offered_again() {
    let mut line = line(false);
    joined_in_the_lobby(&mut line);
    line.cx
        .host()
        .refuse::<Submit<Calls>>("unavailable", "the node is away");
    line.cx.simulate_click("huddle-leave");
    line.wrote();
    assert!(is_offered_again(&line), "{:?}", line.cx.texts());
}

/// The window is small before the view hears so, and what it drew at the press is what stands there.
#[test]
fn the_room_is_small_from_the_press_that_floats_it() {
    let mut line = line(false);
    let placement = line.cx.host().stream::<HostPlacement>();
    placement.send(Placement::default());
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    assert!(line.cx.find("huddle-bar").is_none());
    assert!(line.cx.find("huddle-back").is_some());
    placement.send(Placement {
        floating: true,
        on_top: true,
    });
    line.cx.run_until_parked();
    assert!(line.cx.find("huddle-bar").is_none());
    sized(&mut line, (320., 200.));
    assert!(line.cx.find("huddle-bar").is_none());
    sized(&mut line, (480., 320.));
    assert!(line.cx.find("huddle-bar").is_some());
}

#[test]
fn a_room_whose_float_is_refused_is_laid_out_where_it_is() {
    let mut line = line(false);
    line.cx
        .host()
        .refuse::<HostFloat>("needs_gesture", "not at a press");
    let placement = line.cx.host().stream::<HostPlacement>();
    placement.send(Placement::default());
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    assert!(line.cx.find("huddle-bar").is_some());
    assert!(line.cx.find("huddle-back").is_none());
}

#[test]
fn calling_an_agent_stands_in_its_place_before_the_call_has_started() {
    let mut line = line(false);
    line.cx.host().never::<Submit<Calls>>();
    joined_in_the_lobby(&mut line);
    app_calls_agents(&mut line, true);
    assert!(disabled(&line.cx, "huddle-call-agent"));
    line.cx
        .host()
        .handle::<Submit<Calls>>(|_| Ok(view::testing::applied(Vec::new())));
    line.cx.host().answer_held::<Submit<Calls>>();
    line.cx.run_until_parked();
    assert!(!disabled(&line.cx, "huddle-call-agent"));
}

/// Nobody presses anything for it: the list is the one that stands.
#[test]
fn the_public_huddles_follow_what_starts_and_ends() {
    let mut line = line(false);
    browsing(&mut line);
    assert!(line.cx.has_text("No public huddles right now."));
    line.block(
        ADA,
        Op::StartPublic {
            call: ADAS.into(),
            title: None,
        },
    );
    let row = format!("huddle-public-join-{ADAS}");
    assert!(line.cx.find(&row).is_some(), "{:?}", line.cx.texts());
    line.block(ADA, Op::End { call: ADAS.into() });
    assert!(line.cx.find(&row).is_none(), "{:?}", line.cx.texts());
}

/// Others count who is in the room by their microphones' tracks, so one
/// refused on the check is up in the call, muted.
#[test]
fn whoever_joins_without_a_microphone_is_there_muted() {
    let mut line = line(false);
    line.route.send("place/lobby".into());
    line.cx.run_until_parked();
    let refused = mic(&line);
    let failed = super::super::status(MediaStatus::Failed);
    line.tell(&refused, failed);
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    let microphone = line.pieces().microphone;
    assert_eq!(
        microphone,
        Some((track(MINTED, "mic/1".into()), true)),
        "{:?}",
        line.cx.texts()
    );
}

fn says_what_a_press_does(line: &mut Line, words: &str) {
    line.cx.run_until_parked();
    let said = line.cx.texts();
    let times = said.iter().filter(|said| *said == words).count();
    assert!(
        times >= 2,
        "{words:?} is its title and its button: {said:?}"
    );
    assert!(line.cx.find("huddle-join").is_some());
}

fn names_the_public_huddle(line: &mut Line, title: &str) {
    line.cx.run_until_parked();
    assert!(line.cx.has_text(title), "{:?}", line.cx.texts());
    let button = line.cx.interactivity("huddle-join");
    assert_eq!(button.aria.label.as_deref(), Some(title));
}

#[test]
fn a_public_huddle_is_named_with_who_opened_it_before_it_is_joined() {
    for touch in [false, true] {
        let mut line = line(touch);
        let start = Op::StartPublic {
            call: ADAS.into(),
            title: Some("The evening round".into()),
        };
        line.block(ADA, start);
        browsing(&mut line);
        line.cx
            .simulate_click(&format!("huddle-public-join-{ADAS}"));
        names_the_public_huddle(&mut line, "Join The evening round by ada");
    }
}

#[test]
fn a_public_huddle_you_left_is_offered_no_more_while_the_leave_is_on_its_way() {
    for touch in [false, true] {
        let mut line = line(touch);
        browsing(&mut line);
        line.cx.simulate_click("huddle-create-public");
        line.cx.run_until_parked();
        line.cx.simulate_click("huddle-join");
        line.cx.run_until_parked();
        line.wrote();
        line.cx.host().never::<Submit<Calls>>();
        line.cx.simulate_click("huddle-leave");
        line.wrote();
        let join = format!("huddle-public-join-{MINTED}");
        assert!(line.cx.find("huddle-check-private").is_some());
        assert!(line.cx.find(&join).is_none(), "{:?}", line.cx.texts());
        line.block(
            ME,
            Op::Leave {
                call: MINTED.into(),
            },
        );
        line.cx
            .host()
            .handle::<Submit<Calls>>(|_| Ok(view::testing::applied(Vec::new())));
        line.cx.host().answer_held::<Submit<Calls>>();
        line.cx.run_until_parked();
        assert!(line.cx.find(&join).is_none(), "{:?}", line.cx.texts());
        let other = Op::StartPublic {
            call: ADAS.into(),
            title: None,
        };
        line.block(ADA, other);
        let offered = format!("huddle-public-join-{ADAS}");
        assert!(line.cx.find(&offered).is_some(), "read again");
    }
}

#[test]
fn a_call_on_its_way_is_not_offered_to_be_started() {
    for touch in [false, true] {
        let mut line = line(touch);
        line.cx.host().never::<Submit<Calls>>();
        joined_in_the_lobby(&mut line);
        assert!(line.cx.find("huddle-start").is_none());
        assert!(disabled(&line.cx, "huddle-copy-link"), "it has no link yet");
        assert!(line.cx.find("huddle-solo").is_none(), "not yet known");
    }
}

#[test]
fn the_check_says_on_its_title_and_its_button_what_a_press_starts_or_joins() {
    for touch in [false, true] {
        let mut line = line(touch);
        browsing(&mut line);
        line.cx.simulate_click("huddle-create-public");
        says_what_a_press_does(&mut line, "Start a public huddle");
        browsing(&mut line);
        line.cx.simulate_click("huddle-check-private");
        says_what_a_press_does(&mut line, "Start a private huddle");
        line.route.send("place/lobby/7".into());
        says_what_a_press_does(&mut line, "Start a huddle in the thread");
        line.route.send("place/lobby".into());
        says_what_a_press_does(&mut line, "Start a huddle in the room");

        line.block(
            ADA,
            Op::StartPublic {
                call: ADAS.into(),
                title: None,
            },
        );
        line.block(
            BO,
            Op::StartIn {
                call: "call-bo".into(),
                place: lobby(None),
                invited: vec![],
            },
        );
        browsing(&mut line);
        let join = format!("huddle-public-join-{ADAS}");
        line.cx.simulate_click(&join);
        names_the_public_huddle(&mut line, "Join ada's huddle");
        line.route.send("place/lobby".into());
        says_what_a_press_does(&mut line, "Join the huddle in the room");
        line.route.send(format!("call/{ADAS}"));
        names_the_public_huddle(&mut line, "Join ada's huddle");
    }
}
