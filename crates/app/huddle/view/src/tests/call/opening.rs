//! What stands on the way into a call, into its small window and out of it again: no screen the
//! person did not ask for, and nothing that jumps as an answer lands.
use view::Styled as _;
use view::methods::{HostFloat, HostPlacement, HostTitle, Placement};

use super::*;
use crate::tests::{disabled, toggled};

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
    assert_eq!(
        line.cx.host().requests::<view::methods::HostNavigate>(),
        [view::methods::Navigation::Done]
    );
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

#[test]
fn a_private_room_keeps_start_a_call_in_the_full_window() {
    let mut line = line(false);
    let placement = line.cx.host().stream::<HostPlacement>();
    placement.send(Placement::default());
    line.cx.simulate_click("huddle-head-back");
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-check-private");
    line.cx.run_until_parked();
    assert!(line.cx.has_text("Start a private huddle"));
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    assert!(line.cx.host().requests::<HostFloat>().is_empty());
    assert!(line.sent.borrow().is_empty());
    assert!(line.cx.find("huddle-pin").is_none());
    assert!(line.cx.has_text("Start a call"));
    line.cx.simulate_click("huddle-start");
    line.cx.run_until_parked();
    assert!(line.cx.has_text("Copy link"));
    assert!(line.cx.host().requests::<HostFloat>().is_empty());
    line.cx.simulate_click("huddle-pin");
    line.cx.run_until_parked();
    assert_eq!(line.cx.host().requests::<HostFloat>(), [crate::FLOAT]);
    assert!(line.cx.find("huddle-back").is_some());
}

#[test]
fn a_refused_public_start_never_opens_an_empty_window() {
    let mut line = line(false);
    line.cx.simulate_click("huddle-head-back");
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-create-public");
    line.cx.run_until_parked();
    line.cx.host().never::<Submit<Calls>>();
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    assert!(disabled(&line.cx, "huddle-copy-link"));
    assert!(line.cx.host().requests::<HostFloat>().is_empty());
    assert!(disabled(&line.cx, "huddle-pin"));
    line.cx
        .host()
        .refuse::<Submit<Calls>>("unavailable", "the node is away");
    line.cx.host().answer_held::<Submit<Calls>>();
    line.cx.run_until_parked();
    assert!(line.cx.host().requests::<HostFloat>().is_empty());
    assert!(line.cx.find("huddle-pin").is_none());
    assert!(line.cx.find("huddle-start").is_some());
}

/// The window is small before the view hears so, and what it drew at the press is what stands there.
#[test]
fn the_room_is_small_from_the_press_that_floats_it() {
    let mut line = returning_alone();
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

/// The pane is large before the view hears so, and what it drew at the press is what stands there.
#[test]
fn the_room_is_whole_from_the_press_that_takes_it_back() {
    let (mut line, ..) = in_adas_call(false);
    let placement = floats(&mut line);
    sized(&mut line, (320., 200.));
    assert!(line.cx.find("huddle-bar").is_none());
    line.cx.simulate_click("huddle-back");
    line.cx.run_until_parked();
    assert!(line.cx.find("huddle-bar").is_some());
    placement.send(Placement::default());
    line.cx.run_until_parked();
    assert!(line.cx.find("huddle-bar").is_some());
    sized(&mut line, (768., 500.));
    assert!(line.cx.find("huddle-bar").is_some());
}

#[test]
fn a_room_whose_float_is_refused_is_laid_out_where_it_is() {
    let mut line = returning_alone();
    line.cx
        .host()
        .refuse::<HostFloat>("needs_gesture", "not at a press");
    let placement = line.cx.host().stream::<HostPlacement>();
    placement.send(Placement::default());
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    assert_eq!(line.cx.host().requests::<HostFloat>(), [crate::FLOAT]);
    assert!(line.cx.find("huddle-bar").is_some());
    assert!(line.cx.find("huddle-back").is_none());
}

fn ada_calls(line: &mut Line) {
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME],
        },
    );
}

fn last_title(line: &Line) -> Option<String> {
    let titles = line.cx.host().requests::<HostTitle>();
    titles.last().cloned()
}

#[test]
fn whoever_calls_is_there_from_the_press_that_answers() {
    for touch in [false, true] {
        let mut line = line(touch);
        ada_calls(&mut line);
        line.cx.host().never::<Ask<Calls>>();
        line.cx.simulate_click(&match touch {
            true => "huddle-answer".to_owned(),
            false => format!("huddle-answer-{ADAS}"),
        });
        line.cx.run_until_parked();
        assert_eq!(line.tiles(), ["huddle-tile-2", "huddle-tile-you"]);
        assert!(line.cx.has_text("ada's huddle"), "{:?}", line.cx.texts());
        assert_eq!(last_title(&line).as_deref(), Some("ada's huddle \u{b7} 2"));
        assert!(line.cx.find("huddle-solo").is_none());
    }
}

#[test]
fn a_public_huddle_has_everyone_in_it_and_its_name_from_the_press_that_joins() {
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
        line.cx.run_until_parked();
        line.cx.host().never::<Ask<Calls>>();
        line.cx.simulate_click("huddle-join");
        line.cx.run_until_parked();
        assert_eq!(line.tiles(), ["huddle-tile-2", "huddle-tile-you"]);
        let title = "The evening round by ada";
        assert!(line.cx.has_text(title), "{:?}", line.cx.texts());
        assert_eq!(
            last_title(&line).as_deref(),
            Some("The evening round by ada \u{b7} 2")
        );
    }
}

#[test]
fn the_small_window_shows_who_joined_and_names_them_once() {
    let (mut line, tracks, key) = in_adas_call(false);
    let _placement = floats(&mut line);
    sized(&mut line, (320., 200.));
    let named = |line: &Line| {
        let texts = line.cx.texts();
        texts.iter().filter(|text| *text == "ada").count()
    };
    assert_eq!(line.tiles(), ["huddle-tile-2", "huddle-tile-you"]);
    assert_eq!(named(&line), 1, "{:?}", line.cx.texts());
    line.tell(&key, up());
    assert!(line.cx.has_text("Not connected"));
    line.arrives(&tracks, ADA);
    assert!(!line.cx.has_text("Not connected"));
    assert_eq!(named(&line), 1, "{:?}", line.cx.texts());
}

#[test]
fn your_thumbnail_leaves_the_other_person_in_sight_before_the_view_hears_its_windows_size() {
    for (touch, shape) in [(false, 16. / 9.), (true, 9. / 16.)] {
        let mut line = line(touch);
        let placement = line.cx.host().stream::<HostPlacement>();
        placement.send(Placement::default());
        line.cx.run_until_parked();
        ada_calls(&mut line);
        line.cx.simulate_click(&match touch {
            true => "huddle-answer".to_owned(),
            false => format!("huddle-answer-{ADAS}"),
        });
        line.cx.run_until_parked();
        assert_eq!(line.tiles(), ["huddle-tile-2", "huddle-tile-you"]);
        let yours = line.cx.style("huddle-tile-you");
        let third = view::relative(1. / 3.);
        assert_eq!(yours.size.width, Some(third.into()), "touch: {touch}");
        assert_eq!(yours.size.height, None, "as tall as its width makes it");
        assert_eq!(yours.aspect_ratio, Some(shape));
    }
}

#[test]
fn the_small_window_says_why_a_picture_is_missing() {
    let (mut line, tracks, key) = in_adas_call(false);
    let _placement = floats(&mut line);
    sized(&mut line, (320., 200.));
    line.tell(&key, up());
    line.arrives(&tracks, ADA);
    line.announce(&tracks, huddle::camera_track(ADA), ADA, true);
    line.tell("huddle-picture-2", up());
    let lost = say!(picture_lost);
    assert!(!line.cx.has_text(lost));
    line.tell("huddle-picture-2", gone("publisher_gone"));
    assert!(line.cx.has_text(lost), "{:?}", line.cx.texts());
}

#[test]
fn everyone_keeps_their_place_as_they_are_heard_and_as_the_network_drops() {
    for touch in [false, true] {
        let mut line = line(touch);
        let start = Op::Start {
            call: ADAS.into(),
            invited: vec![ME, ADA],
        };
        line.block(BO, start);
        line.block(ADA, Op::Join { call: ADAS.into() });
        line.cx.simulate_click(&match touch {
            true => "huddle-answer".to_owned(),
            false => format!("huddle-answer-{ADAS}"),
        });
        line.cx.run_until_parked();
        let places = match touch {
            true => vec!["huddle-tile-3", "huddle-tile-you"],
            false => vec!["huddle-tile-3", "huddle-tile-2", "huddle-tile-you"],
        };
        assert_eq!(line.tiles(), places);
        let (tracks, key) = (line.tracks(), mic(&line));
        line.tell(&key, up());
        for who in [ADA, BO] {
            line.arrives(&tracks, who);
            assert_eq!(line.tiles(), places, "{who} is heard");
        }
        tracks.refuse("live_unavailable", "the node was not reached");
        line.cx.run_until_parked();
        line.tell(&key, gone("live_unavailable"));
        assert_eq!(line.tiles(), places, "nobody is heard");
        line.tell(&key, up());
        for who in [ADA, BO] {
            line.arrives(&tracks, who);
            assert_eq!(line.tiles(), places, "{who} is heard again");
        }
    }
}

#[test]
fn your_thumbnail_is_told_from_the_picture_under_it_before_and_after_yours_is_drawn() {
    for is_phone in [false, true] {
        let (mut line, ..) = in_adas_call(is_phone);
        let _placement = (!is_phone).then(|| {
            sized(&mut line, (320., 200.));
            floats(&mut line)
        });
        let is_black = |line: &Line| {
            let black = view::StyleRefinement::default().bg(crate::look::black());
            line.cx.style("huddle-tile-you").background == black.background
        };
        let edge = |line: &Line| line.cx.style("huddle-tile-you").border_color;
        assert!(!is_black(&line), "nothing is drawn yet");
        let grey_on_the_grey_of_hers = Some(view::Theme::light().border_strong);
        assert_eq!(edge(&line), grey_on_the_grey_of_hers);
        let (camera, ..) = super::super::camera_piece(&line.cx).expect("your camera");
        line.tell(&camera, super::super::live("Front Camera"));
        assert!(is_black(&line));
        assert_ne!(edge(&line), grey_on_the_grey_of_hers, "over a picture");
    }
}

#[test]
fn your_thumbnail_and_the_control_agree_on_whether_you_are_heard() {
    let shown = |line: &Line| {
        let is_marked_muted = line.cx.find("huddle-thumbnail-muted").is_some();
        (toggled(&line.cx, "huddle-mic"), is_marked_muted)
    };
    for is_phone in [false, true] {
        let (mut line, _tracks, microphone) = in_adas_call(is_phone);
        let _placement = (!is_phone).then(|| {
            sized(&mut line, (320., 200.));
            floats(&mut line)
        });
        line.tell(&microphone, up());
        assert_eq!(shown(&line), (Some(true), false));
        line.cx.simulate_click("huddle-mic");
        line.cx.run_until_parked();
        assert_eq!(shown(&line), (Some(false), true));
    }
}

#[test]
fn a_call_entered_by_its_link_stays_where_it_is() {
    let mut line = line(false);
    let placement = line.cx.host().stream::<HostPlacement>();
    placement.send(Placement::default());
    ada_calls(&mut line);
    line.route.send(format!("call/{ADAS}"));
    line.cx.run_until_parked();
    assert!(line.cx.find("huddle-bar").is_some());
    assert!(line.cx.host().requests::<HostFloat>().is_empty());
    line.cx.simulate_click("huddle-leave");
    line.wrote();
    assert!(
        matches!(line.cx.host().requests::<Submit<Calls>>().last(), Some(Op::Leave { call }) if call == ADAS)
    );
    assert_eq!(
        line.cx.host().requests::<view::methods::HostNavigate>(),
        [view::methods::Navigation::Done]
    );
    assert!(line.cx.host().requests::<HostUnfloat>().is_empty());
}

/// The sizes of all that stands in your tile.
fn sizes(line: &Line) -> Vec<String> {
    let mut sizes = Vec::new();
    walk(line.cx.node("huddle-tile-you"), &mut |node| {
        let size = node.style().map(|style| &line.cx.styles()[style].size);
        sizes.push(format!("{size:?}"));
    });
    sizes
}

#[test]
fn your_face_is_as_large_at_the_first_look_as_after_the_stage_is_laid_out() {
    let mut line = line(false);
    line.cx.simulate_click("huddle-camera");
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    let first = sizes(&line);
    line.cx
        .simulate_bounds("huddle-grid-at", (16., 16.), (734., 421.));
    line.cx.run_until_parked();
    assert_eq!(sizes(&line), first);
}

/// A room that floated as it was joined was never laid out on the desk it comes back to.
#[test]
fn your_face_is_as_large_at_once_where_the_room_comes_back_to() {
    let mut line = returning_alone();
    let placement = line.cx.host().stream::<HostPlacement>();
    placement.send(Placement::default());
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-camera");
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    placement.send(Placement {
        floating: true,
        on_top: true,
    });
    line.cx.run_until_parked();
    sized(&mut line, (320., 200.));
    line.cx.simulate_click("huddle-back");
    line.cx.run_until_parked();
    let first = sizes(&line);
    line.cx
        .simulate_bounds("huddle-grid-at", (16., 16.), (734., 421.));
    line.cx.run_until_parked();
    assert_eq!(sizes(&line), first);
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

#[test]
fn a_public_huddle_you_are_in_is_listed_once_among_your_own() {
    for touch in [false, true] {
        let mut line = line(touch);
        let mine = "call-me";
        for (who, call) in [(ME, mine), (ADA, ADAS)] {
            let start = Op::StartPublic {
                call: call.into(),
                title: None,
            };
            line.block(who, start);
        }
        browsing(&mut line);
        let is_drawn = |line: &Line, key: String| line.cx.find(&key).is_some();
        assert!(is_drawn(&line, format!("huddle-return-{mine}")));
        assert!(line.cx.has_text("Return to your huddle"));
        assert!(!is_drawn(&line, format!("huddle-public-join-{mine}")));
        assert!(is_drawn(&line, format!("huddle-public-join-{ADAS}")));
        line.block(ADA, Op::End { call: ADAS.into() });
        assert!(!is_drawn(&line, format!("huddle-public-join-{ADAS}")));
        let none = "No other public huddles right now.";
        assert!(line.cx.has_text(none), "{:?}", line.cx.texts());
    }
}

/// The person at `row` of those to invite: Ada is the first, Bo the second.
fn invites(line: &mut Line, touch: bool, row: usize) {
    line.cx.simulate_click("huddle-invite");
    line.cx.run_until_parked();
    line.cx.simulate_click(&match touch {
        true => format!("huddle-invite-{row}"),
        false => format!("huddle-menu-{row}"),
    });
    line.cx.run_until_parked();
    line.wrote();
}

/// The program says when a ring ends, so what stands never outlasts it.
#[test]
fn whom_you_invite_is_said_for_as_long_as_the_call_rings_them() {
    for touch in [false, true] {
        let mut line = line(touch);
        line.cx.simulate_click("huddle-join");
        line.cx.run_until_parked();
        line.cx.simulate_click("huddle-start");
        line.cx.run_until_parked();
        line.wrote();
        let said = |line: &Line| seen_in(&line.cx, "huddle-solo");
        let alone = "Only you are here. Invite someone, or copy the link.";
        assert_eq!(said(&line), [alone]);
        invites(&mut line, touch, 1);
        assert_eq!(said(&line), ["Calling bo"]);
        line.block(
            BO,
            Op::Decline {
                call: MINTED.into(),
            },
        );
        assert_eq!(said(&line), [alone], "bo said no");
        invites(&mut line, touch, 0);
        assert_eq!(said(&line), ["Calling ada"]);
        let rung_out = line.now.get() + huddle::RING_MS / 1000;
        line.pass(rung_out);
        assert_eq!(said(&line), [alone], "ada did not answer");
        assert_eq!(last_title(&line).as_deref(), Some("Just you"));
        line.block(
            ADA,
            Op::Join {
                call: MINTED.into(),
            },
        );
        assert_eq!(last_title(&line).as_deref(), Some("2 people"));
    }
}

#[test]
fn whom_a_call_still_rings_is_said_beside_who_is_in_it() {
    for touch in [false, true] {
        let mut line = line(touch);
        let start = Op::Start {
            call: ADAS.into(),
            invited: vec![ME, BO],
        };
        line.block(ADA, start);
        line.cx.simulate_click(&match touch {
            true => "huddle-answer".to_owned(),
            false => format!("huddle-answer-{ADAS}"),
        });
        line.cx.run_until_parked();
        line.wrote();
        assert_eq!(seen_in(&line.cx, "huddle-ringing"), ["Calling bo"]);
        assert!(line.cx.find("huddle-solo").is_none());
        line.block(BO, Op::Join { call: ADAS.into() });
        assert!(line.cx.find("huddle-ringing").is_none());
    }
}

/// One under the other, so a note covers nothing however many lines it takes.
#[test]
fn on_a_phone_what_the_room_says_stands_line_under_line() {
    let mut line = line(true);
    let note = refused_in_your_call(&mut line);
    invites(&mut line, true, 1);
    assert_eq!(seen_in(&line.cx, "huddle-network"), [note]);
    let mut beside = Vec::new();
    walk(line.cx.root(), &mut |node| {
        let named = |child: &Node| child.identity().and_then(|id| id.name().map(str::to_owned));
        let names: Vec<String> = node.children().iter().filter_map(named).collect();
        if names.iter().any(|name| name == "huddle-network") {
            beside = names;
        }
    });
    assert_eq!(beside, ["huddle-network", "huddle-solo"]);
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
    let says_none = |line: &Line| line.cx.has_text("No public huddles right now.");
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
        assert!(!says_none(&line), "others may be in it still");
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
        assert!(says_none(&line), "{:?}", line.cx.texts());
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
fn a_public_huddle_that_goes_on_without_you_is_never_said_not_to_be_there() {
    let says_none = |line: &Line| line.cx.has_text("No public huddles right now.");
    for touch in [false, true] {
        let mut line = line(touch);
        browsing(&mut line);
        assert!(says_none(&line));
        line.cx.simulate_click("huddle-create-public");
        line.cx.run_until_parked();
        line.cx.simulate_click("huddle-join");
        line.cx.run_until_parked();
        let call = String::from(MINTED);
        line.block(ADA, Op::Join { call: call.clone() });
        line.cx.host().never::<Submit<Calls>>();
        line.cx.simulate_click("huddle-leave");
        line.wrote();
        assert!(!says_none(&line), "the leave is on its way");
        line.block(ME, Op::Leave { call });
        line.cx.host().never::<Ask<Calls>>();
        line.cx
            .host()
            .handle::<Submit<Calls>>(|_| Ok(view::testing::applied(Vec::new())));
        line.cx.host().answer_held::<Submit<Calls>>();
        line.cx.run_until_parked();
        assert!(!says_none(&line), "the list is read again");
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
        if !touch {
            assert!(disabled(&line.cx, "huddle-pin"));
            assert!(line.cx.host().requests::<HostFloat>().is_empty());
        }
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
