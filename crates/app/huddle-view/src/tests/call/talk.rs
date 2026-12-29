//! The key held down to be heard while muted, from the press to whatever ends it.
use view::prelude::*;
use view::wire::{DispatchPhase, Event, interactivity};
use view::{Keystroke, Modifiers};

use super::pointing::{LAYER, told, watching};
use super::*;
use crate::shortcuts::TALK;
use crate::tests::focused;

const ROOM: &str = "huddle-room";
const MIC: &str = "huddle-mic";
const SHARE: &str = "huddle-share";

fn mutes_by_hand(line: &mut Line) -> String {
    let key = mic(line);
    line.tell(&key, up());
    line.cx.simulate_press(MIC);
    line.cx.run_until_parked();
    line.tell(&key, closed());
    assert!(!is_sent(line) & is_drawn_muted(line));
    key
}

fn closed() -> MediaState {
    MediaState {
        status: MediaStatus::Starting,
        ..up()
    }
}

fn is_sent(line: &Line) -> bool {
    let (_, muted) = line.pieces().microphone.expect("your microphone's piece");
    !muted
}

fn is_drawn_muted(line: &Line) -> bool {
    let marks = ["huddle-mark-muted", "huddle-thumbnail-muted"];
    marks.iter().any(|mark| line.cx.find(mark).is_some())
}

fn goes_down(line: &mut Line, at: &str) {
    line.cx.simulate_key_down(at, "space");
    line.cx.run_until_parked();
}

fn comes_up(line: &mut Line, at: &str) {
    line.cx.simulate_key_up(at, "space");
    line.cx.run_until_parked();
}

fn repeats(line: &mut Line) {
    let handler = line.cx.interactivity(ROOM).on_key_down;
    let press = KeyDownEvent {
        keystroke: Keystroke::parse("space").unwrap(),
        is_held: true,
        prefer_character_input: false,
    };
    line.cx.simulate_event(Event::KeyDown {
        handler: handler.expect("the room hears keys"),
        phase: DispatchPhase::Bubble,
        event: interactivity::KeyDown::from(&press),
    });
    line.cx.run_until_parked();
}

#[test]
fn somebody_muted_is_heard_while_the_key_is_down() {
    let (mut line, _tracks, _) = in_adas_call(false);
    let key = mutes_by_hand(&mut line);
    assert_eq!(focused(&line.cx).as_deref(), Some(ROOM));
    goes_down(&mut line, ROOM);
    assert!(is_sent(&line));
    assert!(super::heard::is_told(&line, "Unmuted"));
    assert!(is_drawn_muted(&line), "nobody hears a word said now");
    line.tell(&key, up());
    assert!(!is_drawn_muted(&line));
    repeats(&mut line);
    assert!(is_sent(&line));
    comes_up(&mut line, ROOM);
    assert!(!is_sent(&line) & is_drawn_muted(&line));
    assert!(super::heard::is_told(&line, "Muted"));
}

fn shift_or_command_changes(line: &mut Line, now: Modifiers) {
    let changed = ModifiersChangedEvent {
        modifiers: now,
        capslock: Default::default(),
    };
    line.cx.simulate_modifiers_changed(ROOM, changed);
    line.cx.run_until_parked();
}

#[test]
fn a_key_held_on_after_it_let_go_opens_nothing() {
    let (mut line, _tracks, _) = in_adas_call(false);
    mutes_by_hand(&mut line);
    goes_down(&mut line, ROOM);
    let command = Modifiers {
        platform: true,
        ..Modifiers::default()
    };
    shift_or_command_changes(&mut line, command);
    assert!(!is_sent(&line), "a Mac would not tell it came up");
    repeats(&mut line);
    assert!(!is_sent(&line));
}

#[test]
fn a_key_that_comes_up_as_another_without_its_shift_lets_go() {
    let (mut line, _tracks, _) = in_adas_call(false);
    line.cx.simulate_shortcut(TALK, &["!"]);
    mutes_by_hand(&mut line);
    line.cx.simulate_focus(ROOM);
    line.cx.simulate_key_down(ROOM, "!");
    line.cx.run_until_parked();
    assert!(is_sent(&line));
    shift_or_command_changes(&mut line, Modifiers::default());
    line.cx.simulate_key_up(ROOM, "1");
    line.cx.run_until_parked();
    assert!(!is_sent(&line));
}

#[test]
fn no_call_begins_with_a_key_held_in_the_one_before() {
    let (mut line, _tracks, _) = in_adas_call(false);
    mutes_by_hand(&mut line);
    goes_down(&mut line, ROOM);
    line.cx.update(&line.view, |view, _, cx| {
        view.hang_up(cx);
        view.enter_call("call-next".into(), Default::default(), cx);
    });
    line.cx.run_until_parked();
    let microphone = line.pieces().microphone;
    assert_eq!(microphone, Some((track("call-next", "mic/1".into()), true)));
}

#[test]
fn unmuted_while_the_key_is_down_you_stay_unmuted() {
    for by_hand in [false, true] {
        let (mut line, _tracks, _) = in_adas_call(false);
        mutes_by_hand(&mut line);
        goes_down(&mut line, ROOM);
        match by_hand {
            true => line.cx.simulate_press(MIC),
            false => {
                line.cx.simulate_focus(ROOM);
                line.cx.simulate_key_down(ROOM, "m");
            }
        }
        comes_up(&mut line, ROOM);
        assert!(is_sent(&line) & !is_drawn_muted(&line));
    }
}

#[test]
fn a_refused_microphone_held_open_is_said_and_drawn_muted() {
    let (mut line, _tracks, _) = in_adas_call(false);
    mutes_by_hand(&mut line);
    goes_down(&mut line, ROOM);
    let key = mic(&line);
    let denied = MediaState {
        status: MediaStatus::Denied,
        ..up()
    };
    line.tell(&key, denied);
    assert!(line.cx.find("huddle-microphone-off").is_some());
    assert!(is_drawn_muted(&line));
    comes_up(&mut line, ROOM);
    assert!(line.cx.find("huddle-microphone-off").is_none());
    goes_down(&mut line, ROOM);
    assert_ne!(mic(&line), key, "it is asked for again");
}

#[test]
fn a_control_walked_to_keeps_the_key_and_one_come_to_meanwhile_does_not() {
    let (mut line, _tracks, _) = in_adas_call(false);
    mutes_by_hand(&mut line);
    line.cx.simulate_focus(SHARE);
    goes_down(&mut line, SHARE);
    assert!(!is_sent(&line));
    assert_eq!(focused(&line.cx).as_deref(), Some(SHARE));
    line.cx.simulate_focus(ROOM);
    goes_down(&mut line, ROOM);
    line.cx.simulate_focus(SHARE);
    goes_down(&mut line, SHARE);
    assert_eq!(focused(&line.cx).as_deref(), Some(ROOM));
    assert!(is_sent(&line));
    comes_up(&mut line, ROOM);
    assert!(!is_sent(&line));
}

#[test]
fn the_key_talks_from_a_shared_picture_and_draws_nothing() {
    let (mut line, _tracks) = watching(false);
    mutes_by_hand(&mut line);
    line.cx.simulate_focus(LAYER);
    goes_down(&mut line, LAYER);
    assert!(is_sent(&line));
    assert!(told(&line).is_empty());
    comes_up(&mut line, LAYER);
    assert!(!is_sent(&line));
}

#[test]
fn the_microphones_tip_names_the_key_to_whoever_is_muted() {
    let (mut line, _tracks, _) = in_adas_call(false);
    let tip = |line: &mut Line| {
        line.cx.simulate_hover(MIC, true);
        let told = line.cx.last_frame().tooltip_responses.clone();
        let mut said = Vec::new();
        for content in told.iter().filter_map(|told| told.content.as_deref()) {
            walk(content, &mut |node| {
                if let Node::Text(text) = node {
                    said.push(text.content.clone());
                }
            });
        }
        said.join("|")
    };
    assert_eq!(tip(&mut line), "Microphone (M)");
    mutes_by_hand(&mut line);
    assert_eq!(tip(&mut line), "Microphone (M) \u{b7} Hold Space to talk");
}
