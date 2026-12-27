//! What the view says, once: every sentence the phone's tree shows, and
//! each one the desktop's tree shows too (the trouble a piece reports, the
//! names of the toggles, what a device list and a picker say, the room's
//! words). A sentence only the desktop says stays in its tree.
pub(crate) use huddle_contract::told::{asking_to_join, calling, huddle_with};
use view::prelude::*;

use crate::{DoorStage, Kind, RECORD_SECONDS, Which};

/// Which piece a trouble line speaks of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Device {
    Camera,
    Microphone,
}

/// The view's name, and the window's title on the check.
pub(crate) const HUDDLE: &str = "Huddle";

pub(crate) const ARRIVING: &str = "Opening the huddle";

pub(crate) const READING_ROOMS: &str = "Reading public huddles";
pub(crate) const NO_ROOMS: &str = "No public huddles right now.";
pub(crate) fn public_rooms(count: usize) -> String {
    match count {
        0 => NO_ROOMS.to_owned(),
        count => design::plural(count as u64, "public huddle", "public huddles"),
    }
}

pub(crate) const JOIN: &str = "Join";
pub(crate) fn join_room(title: &str) -> String {
    format!("Join {title}")
}
pub(crate) fn room_title(title: Option<&str>, creator: &str) -> String {
    match title {
        Some(title) => format!("{title} by {creator}"),
        None => format!("{creator}'s huddle"),
    }
}

/// The window's title in the room: just you, or how many are in it.
pub(crate) fn in_the_room(people: usize) -> String {
    match people {
        0 | 1 => "Huddle \u{b7} just you".into(),
        people => format!("Huddle \u{b7} {people}"),
    }
}

/// A picker naming no device the host listed: the system picks.
pub(crate) const SYSTEM_DEFAULT: &str = "System default";

/// A device list with nothing in it.
pub(crate) const NONE_FOUND: &str = "None found";

/// A device list the host has not answered yet.
pub(crate) const LISTING: &str = "Looking for devices";

pub(crate) const LISTING_PEOPLE: &str = "Looking for people";

/// Your tile's and your chip's name.
pub(crate) const YOU: &str = "You";

/// After your name while the picture is mirrored.
pub(crate) const MIRRORED: &str = "\u{b7} mirrored";

/// The marks a chip carries, as a reader names them.
pub(crate) const MUTED: &str = "Muted";
pub(crate) const SPEAKING: &str = "Speaking";

/// Under your face while the camera is off.
pub(crate) const CAMERA_IS_OFF: &str = "Your camera is off";

/// A camera slow to open.
pub(crate) const OPENING_CAMERA: &str = "Waiting for the camera";

pub(crate) const MICROPHONE_LEVEL: &str = "Microphone level";
pub(crate) fn level(speaking: bool) -> &'static str {
    match speaking {
        true => "Hears you",
        false => "Quiet",
    }
}

/// The speaker test, and the test while it sounds.
pub(crate) const TEST: &str = "Test";
pub(crate) const PLAYING: &str = "Playing";

/// Why the last speaker test did not sound, as the host said.
pub(crate) fn test_failed(why: &str) -> String {
    format!("Test failed: {}.", design::clause(why))
}

/// Why the speaker did not play a recording or the live loop, as the host said.
pub(crate) fn unheard(why: &str) -> String {
    format!("Nothing played. {why}")
}

/// The live loop's control.
pub(crate) const HEAR_MYSELF: &str = "Hear myself live";

/// The mirror's control.
pub(crate) const MIRROR: &str = "Mirror my picture";

/// What a reader without an account cannot do.
pub(crate) const TO_JOIN: &str = "start or join a huddle";

/// Into the room, by what a press there starts or joins.
pub(crate) const START_PUBLIC: &str = "Start a public huddle";
pub(crate) const START_PRIVATE: &str = "Start a private huddle";
pub(crate) const JOIN_IN_ROOM: &str = "Join the huddle in the room";
pub(crate) const JOIN_IN_THREAD: &str = "Join the huddle in the thread";
pub(crate) fn start_in(place: &huddle_contract::Place) -> String {
    let place = match place.thread {
        Some(_) => "thread",
        None => "room",
    };
    format!("Start a huddle in the {place}")
}
pub(crate) fn return_to(caller: &str) -> String {
    format!("Return to {caller}'s huddle")
}

/// Out of the room.
pub(crate) const LEAVE: &str = "Leave";

/// The room says when no one else is in it: Invite rings people, and a
/// call's link brings them to its door.
pub(crate) fn solo(call: bool) -> &'static str {
    match call {
        false => "Only you are here. Invite someone, or start a call and share its link.",
        true => "Only you are here. Invite someone, or copy the link.",
    }
}

pub(crate) fn not_connected_yet(names: &[String]) -> Option<String> {
    let are = match names {
        [_] => "is",
        _ => "are",
    };
    listed(names).map(|names| format!("{names} joined, but {are} not connected yet."))
}
pub(crate) const NOT_CONNECTED: &str = "Not connected";

/// What fixes a device's trouble.
pub(crate) const OPEN_SETTINGS: &str = "Open Settings";
pub(crate) const TRY_AGAIN: &str = "Try again";

pub(crate) fn open_settings(device: Device) -> String {
    format!("{OPEN_SETTINGS} for the {}", named(device))
}

pub(crate) fn try_again(device: Device) -> String {
    format!("{TRY_AGAIN} with the {}", named(device))
}

/// What lets a device's trouble in the room be: the device stays off.
pub(crate) const KEEP_OFF: &str = "Keep it off";
pub(crate) fn keep_off(device: Device) -> String {
    format!("Keep the {} off", named(device))
}

fn named(device: Device) -> &'static str {
    match device {
        Device::Camera => "camera",
        Device::Microphone => "microphone",
    }
}

/// A build without camera and microphone.
pub(crate) const UNSUPPORTED: &str = "No camera or microphone in this build";
pub(crate) const UNSUPPORTED_DETAIL: &str = "This copy of Ducktape was built without camera and \
     microphone support, so a huddle has nothing to carry. Install a full build.";

/// The room's clock, and who is in the room.
pub(crate) fn in_room(clock: &str, people: usize) -> String {
    match people {
        0 | 1 => format!("{clock} \u{b7} only you"),
        people => format!("{clock} \u{b7} {people}"),
    }
}

const IN_THIS_HUDDLE: &str = "In this huddle";

/// Over the names of everyone in the room.
pub(crate) fn everyone(people: usize) -> String {
    format!("{IN_THIS_HUDDLE} \u{b7} {people}")
}

/// The count by the bar's people glyph, as a reader hears it.
pub(crate) fn in_the_huddle(people: usize) -> String {
    format!("{people} in the huddle")
}

/// The chip past the stage: the people not on it.
pub(crate) fn more(people: usize) -> String {
    format!("+{people}")
}

/// The same chip, as a reader hears it.
pub(crate) fn more_in_the_huddle(people: usize) -> String {
    format!("{people} more in the huddle")
}

// ---------- the call ----------

/// An account identity names nothing for.
pub(crate) fn account(number: u64) -> String {
    format!("account {number}")
}

/// A ring's answers.
pub(crate) const ANSWER: &str = "Answer";
pub(crate) const DECLINE: &str = "Decline";

pub(crate) fn answer(caller: &str) -> String {
    format!("{ANSWER} {caller}")
}
pub(crate) fn decline(caller: &str) -> String {
    format!("{DECLINE} {caller}")
}
pub(crate) const DECLINED: &str = "Declined";

pub(crate) fn rung(name: &str) -> String {
    format!("Calling {name}")
}

pub(crate) fn came(name: &str, people: usize) -> String {
    format!("{name} joined, {}", in_the_huddle(people))
}
pub(crate) fn left(name: &str, people: usize) -> String {
    match people {
        0 | 1 => format!("{name} left, only you are here"),
        people => format!("{name} left, {}", in_the_huddle(people)),
    }
}
pub(crate) fn shares(name: &str) -> String {
    format!("{name} is sharing their screen")
}
pub(crate) fn shares_no_more(name: &str) -> String {
    format!("{name} stopped sharing")
}
pub(crate) fn agent_came(caller: &str) -> String {
    format!("{caller}'s agent joined")
}
pub(crate) fn agent_left(caller: &str) -> String {
    format!("{caller}'s agent left")
}

fn listed(names: &[String]) -> Option<String> {
    let (last, rest) = names.split_last()?;
    Some(match rest.is_empty() {
        true => last.clone(),
        false => format!("{} and {last}", rest.join(", ")),
    })
}

pub(crate) fn unheard_people(names: &[String]) -> Option<String> {
    listed(names).map(|names| format!("You can't hear {names}"))
}

/// The invite control and its list.
pub(crate) const INVITE: &str = "Invite";
pub(crate) const INVITE_PEOPLE: &str = "Invite people";

pub(crate) const SHOW_MORE: &str = "Show more";

/// The invite list with no one in it.
pub(crate) const NO_ONE_TO_INVITE: &str = "No one else on this network yet";

/// Start a call with no one rung: its link is what brings people in.
pub(crate) const START_CALL: &str = "Start a call";

/// The call's link onto the clipboard, and the control's word once it is.
pub(crate) const COPY_LINK: &str = "Copy link";
pub(crate) const LINK_COPIED: &str = "Link copied";

pub(crate) const CARD_RAISE: &str = "Show on the lock screen";
pub(crate) const CARD_LOWER: &str = "Take off the lock screen";

// ---------- an agent's voice ----------

/// The control that calls an agent into a call held at a place, and the
/// one that sends yours away.
pub(crate) const CALL_AGENT: &str = "Call an agent";
pub(crate) const DISMISS_AGENT: &str = "Dismiss";
pub(crate) const CALL_NO_AGENT: &str = "Cancel";

/// An agent someone called, as its line says it: who called it, and how
/// long it has spoken.
pub(crate) fn voice_of(caller: &str, spoken: &str) -> String {
    format!("Agent called by {caller} \u{b7} {spoken}")
}

pub(crate) fn agent_failed(why: &str) -> String {
    format!("Couldn't call your agent: {why}")
}

/// Your agent's call ended, in the host's words.
pub(crate) fn voice_ended(why: &str) -> String {
    format!("The agent left: {why}")
}

pub(crate) fn said_by(speaker: &str, said: &str) -> String {
    format!("{speaker}: {said}")
}
pub(crate) const SOMEONE: &str = "Someone";

pub(crate) const TRANSCRIPT: &str = "Transcript";

// ---------- the door ----------

/// A knock's answers.
pub(crate) const LET_IN: &str = "Let in";
pub(crate) const TURN_AWAY: &str = "Turn away";

pub(crate) fn let_in(name: &str) -> String {
    format!("{LET_IN} {name}")
}
pub(crate) fn turn_away(name: &str) -> String {
    format!("{TURN_AWAY} {name}")
}
pub(crate) fn was_let_in(name: &str) -> String {
    format!("{name} let in")
}
pub(crate) fn was_turned_away(name: &str) -> String {
    format!("{name} turned away")
}

pub(crate) fn knocking(names: &[String]) -> Option<String> {
    match names {
        [one] => Some(asking_to_join(one)),
        several => listed(several).map(|names| format!("{names} are asking to join")),
    }
}

/// What the knocker's screen says at each stage: a title and the line
/// under it.
pub(crate) fn at_the_door(stage: DoorStage, caller: &str) -> (String, &'static str) {
    match stage {
        DoorStage::Asking => (
            format!("{caller} is in a call"),
            "You were not asked in. Ask to join, and someone in the call can let you in.",
        ),
        DoorStage::Waiting => (
            "Waiting for someone to let you in".into(),
            "The people in the call see you asking.",
        ),
        DoorStage::TurnedAway => ("You were not let in.".into(), ""),
        DoorStage::NoAnswer => ("No one answered.".into(), "Ask again, or come back later."),
    }
}

/// The knocker's controls: the ask, its cancel, asking again, and back to
/// the check.
pub(crate) const ASK_TO_JOIN: &str = "Ask to join";
pub(crate) const NOT_NOW: &str = "Not now";
pub(crate) const CANCEL: &str = "Cancel";
pub(crate) const ASK_AGAIN: &str = "Ask again";
pub(crate) const BACK: &str = "Back";

/// A link to a call there is none of.
pub(crate) const NO_SUCH_CALL: &str = "There is no such call.";

pub(crate) const RECONNECTING: &str = "Reconnecting";
pub(crate) const CONNECTING: &str = "Connecting";
pub(crate) const NO_WAY_IN: &str = "The call can't be reached through your node yet. Still trying";

pub(crate) const VOICE_LOST: &str = "\u{b7} can't be heard";
pub(crate) const NO_PICTURE_YET: &str = "\u{b7} no picture yet";
pub(crate) const PICTURE_LOST: &str = "\u{b7} picture lost";
pub(crate) const PICTURE_UNSUPPORTED: &str = "\u{b7} this app can't show the picture";

/// A call refused by the program or the node, said in the room.
pub(crate) fn call_trouble(why: &str) -> String {
    format!("The call did not go through: {why}")
}

/// How a thing asked for stands already, as the program told it.
pub(crate) fn stands(how: &str) -> String {
    format!("{}.", design::capital(how))
}

pub(crate) const NO_CALL: &str = "No call is on.";

/// The call ended under the person: the caller ended it, or it was over.
pub(crate) const CALL_ENDED: &str = "The call ended.";

/// Out of a call that goes on: left from another device, or taken out of it.
pub(crate) const OUT_OF_IT: &str = "You are no longer in the call.";

/// Why an op of the call is not known to have gone through: the node
/// never said.
pub(crate) const NO_ANSWER: &str = "no answer came back";

/// Why an op of the call did not go through: no block carried it, and none can now.
pub(crate) const NO_BLOCK: &str = "the network didn’t take it in time";

/// A kind of device, as its picker's label and its group in a menu say it.
pub(crate) fn kind(kind: Kind) -> &'static str {
    match kind {
        Kind::Camera => "Camera",
        Kind::Microphone => "Microphone",
        Kind::Speaker => "Speaker",
        Kind::Person => "People",
    }
}

/// A device menu's name.
pub(crate) fn menu(which: Which) -> &'static str {
    match which {
        Which::Kind(of) => kind(of),
        Which::Sound => "Microphone and speaker",
        Which::Routes => PLAY_THROUGH,
        Which::Invite => INVITE_PEOPLE,
        Which::Here => IN_THIS_HUDDLE,
    }
}

pub(crate) const MICROPHONE: &str = "Microphone";
pub(crate) const CAMERA: &str = "Camera";

pub(crate) fn muted_now(muted: bool) -> &'static str {
    match muted {
        true => MUTED,
        false => "Unmuted",
    }
}
pub(crate) fn camera_now(off: bool) -> &'static str {
    match off {
        true => "Camera off",
        false => "Camera on",
    }
}

pub(crate) fn room_keys(microphone: Option<String>, camera: Option<String>) -> String {
    each_key([
        (microphone, "mutes you"),
        (camera, "turns your camera on and off"),
    ])
}

fn each_key<const N: usize>(does: [(Option<String>, &str); N]) -> String {
    let keyed = does.into_iter().filter_map(|(key, does)| {
        let key = match key?.as_str() {
            "+" => "Plus".to_owned(),
            "-" => "Minus".to_owned(),
            key => key.to_owned(),
        };
        Some(format!("{key} {does}"))
    });
    keyed.collect::<Vec<_>>().join(", ")
}

pub(crate) const CANNOT_SHARE: &str = "This device can't share its screen yet";
pub(crate) const SHARING_YOURS: &str = "You're sharing your screen";
pub(crate) const SHARING_STOPPED: &str = "You stopped sharing your screen";

pub(crate) const SHARE: &str = "Share screen";

pub(crate) fn screen_of(name: &str) -> String {
    format!("{name}'s screen")
}

pub(crate) fn point_at(name: &str, touch: bool) -> String {
    match touch {
        true => format!("Hold and draw on {name}'s screen"),
        false => format!("Point at {name}'s screen"),
    }
}

pub(crate) fn pointing_keys(
    closer: Option<String>,
    further: Option<String>,
    whole: Option<String>,
) -> String {
    let looks = each_key([
        (closer, "looks closer"),
        (further, "looks further"),
        (whole, "shows it whole"),
    ]);
    format!("Arrow keys move your pointer, Space draws, Escape takes it away. {looks}")
}
pub(crate) const DRAWING: &str = "Drawing";
pub(crate) const DRAWN: &str = "Line drawn";

pub(crate) fn zoomed(times: f32) -> String {
    format!("Zoom {:.0}%", times * 100.)
}

/// Record and play back, as its control says it: to start, or to stop
/// the recording or the playback under way.
pub(crate) fn record(playback: &Playback) -> String {
    match playback {
        Playback::Idle => format!("Record {RECORD_SECONDS} s and play back"),
        Playback::Recording => "Stop".into(),
        Playback::Playing => "Stop playback".into(),
    }
}

/// The line under Record: what waits for the microphone, what the
/// recording does, or what it is for. A recording's countdown follows
/// [`RECORDING`].
pub(crate) fn record_line(muted: bool, playback: &Playback) -> &'static str {
    match playback {
        _ if muted => "Unmute to test your microphone.",
        Playback::Recording => RECORDING,
        Playback::Playing => PLAYING_BACK,
        Playback::Idle => "Hear how you sound to others.",
    }
}

/// A recording played back to you.
pub(crate) const PLAYING_BACK: &str = "Playing it back";

pub(crate) const RECORDS: &str = "Recording";

/// A recording under way, before its countdown.
pub(crate) const RECORDING: &str = "Recording\u{2026} say something \u{b7}\u{a0}";

/// Joining with a device that is missing.
pub(crate) fn join_without(device: Device) -> &'static str {
    match device {
        Device::Camera => "Join without camera",
        Device::Microphone => "Join without a microphone",
    }
}

// ---------- the phone's own ----------

/// The check's title row, under the view's name.
pub(crate) const CHECK_CAPTION: &str = "Check your camera and microphone";

/// The check's sections.
pub(crate) const SOUND: &str = "Sound";
pub(crate) const PICTURE: &str = "Picture";

/// The sound sheet's head, and its foot.
pub(crate) const PLAY_THROUGH: &str = "Play sound through";
pub(crate) const MICROPHONE_FOLLOWS: &str =
    "The microphone follows: AirPods or a headset bring their own.";

/// The room's sound control, named with the route.
pub(crate) fn sound(route: &str) -> String {
    format!("{SOUND}: {route}")
}

/// Under "Hear myself live", by where the sound goes: through a
/// loudspeaker (or a route not listed yet) the phone refuses the loop and
/// says why.
pub(crate) fn hear_myself_line(route: Option<AudioKind>) -> &'static str {
    match route {
        Some(AudioKind::Headphones) => {
            "Headphones connected: hear your own microphone as you speak."
        }
        Some(AudioKind::Earpiece | AudioKind::Other) => "Hear your own microphone as you speak.",
        Some(AudioKind::Speaker) | None => {
            "Through the speaker your voice loops back into the microphone and howls. Connect \
             headphones to hear yourself."
        }
    }
}

/// Under "Mirror my picture".
pub(crate) const MIRROR_LINE: &str = "Front camera only; the back camera is never mirrored.";

/// The flip, by the camera it switches to.
pub(crate) fn flip(to: Facing) -> &'static str {
    match to {
        Facing::Back => "Switch to the back camera",
        _ => "Switch to the front camera",
    }
}

/// While the system asks whether the camera may be used.
pub(crate) const ALLOW_CAMERA: &str = "Allow the camera when your phone asks.";

// ---------- troubles ----------

/// What a trouble is called where both designs call it the same: a
/// refused, busy or failed device.
fn called(device: Device, status: &MediaStatus) -> &'static str {
    let camera = device == Device::Camera;
    let either = |of_camera, of_microphone| if camera { of_camera } else { of_microphone };
    match status {
        MediaStatus::Denied => either("Camera access is off", "Microphone access is off"),
        MediaStatus::Busy => either(
            "Another app is using the camera",
            "Another app is using the microphone",
        ),
        _ => either("The camera did not start", "The microphone did not start"),
    }
}

/// The host's words for the trouble (`detail`), else `fallback`.
fn detail_or(state: &MediaState, fallback: &str) -> String {
    match state.detail.is_empty() {
        true => fallback.to_owned(),
        false => state.detail.clone(),
    }
}

/// The title and the line under it for a device's trouble on the desktop:
/// the platform's fix line, or why the device went away, is the host's
/// (`detail`); with none, the Linux one.
pub(crate) fn trouble(device: Device, state: &MediaState) -> (&'static str, String) {
    let camera = device == Device::Camera;
    let noun = if camera { "camera" } else { "microphone" };
    match state.status {
        MediaStatus::Denied => {
            let fix = detail_or(
                state,
                &format!(
                    "Check the device's permissions (or your desktop's {}), then try again.",
                    if camera {
                        "camera portal"
                    } else {
                        "sound settings"
                    }
                ),
            );
            let why = match state.opens_settings {
                true => format!("Ducktape is not allowed to use the {noun}."),
                false => format!("Your system refused this app the {noun}."),
            };
            (called(device, &state.status), format!("{why} {fix}"))
        }
        MediaStatus::NoDevice => (
            if camera {
                "No camera found"
            } else {
                "No microphone found"
            },
            "Plug one in, then try again.".into(),
        ),
        MediaStatus::Gone => (
            if camera {
                "The camera went away"
            } else {
                "The microphone went away"
            },
            detail_or(
                state,
                match camera {
                    true => {
                        "It was unplugged or its driver stopped. The last picture is gone; \
                         plug it back in and try again."
                    }
                    false => {
                        "It was unplugged or its driver stopped; plug it back in and try again."
                    }
                },
            ),
        ),
        MediaStatus::Busy => (
            called(device, &state.status),
            "Close it (a browser tab, Zoom, OBS), then try again.".into(),
        ),
        MediaStatus::Failed | MediaStatus::Unsupported => {
            (called(device, &state.status), detail_or(state, ""))
        }
        MediaStatus::Starting | MediaStatus::Live => ("", String::new()),
    }
}

/// The title and the line under it for a device's trouble on a phone,
/// where a call or another app takes a device over and Settings is the
/// one way back to a refused one: a camera's card says both; a
/// microphone's trouble is one line, [`phone_line`].
pub(crate) fn phone_trouble(device: Device, state: &MediaState) -> (&'static str, String) {
    let camera = device == Device::Camera;
    let either = |of_camera: &'static str, of_microphone: &'static str| match camera {
        true => of_camera,
        false => of_microphone,
    };
    match state.status {
        MediaStatus::Denied => (
            called(device, &state.status),
            either(
                "Ducktape is not allowed to use the camera. Allow it in Settings, then try again.",
                "Allow it in Settings, then try again.",
            )
            .into(),
        ),
        MediaStatus::Busy => (
            called(device, &state.status),
            either("Close it, then try again.", "").into(),
        ),
        MediaStatus::Gone => (
            either("The camera stopped", "The microphone stopped"),
            detail_or(
                state,
                either(
                    "A phone call or another app took it over. When that is done, try again.",
                    "",
                ),
            ),
        ),
        MediaStatus::NoDevice => (
            either("No camera on this device", "No microphone on this device"),
            String::new(),
        ),
        MediaStatus::Failed | MediaStatus::Unsupported => {
            (called(device, &state.status), detail_or(state, ""))
        }
        MediaStatus::Starting | MediaStatus::Live => ("", String::new()),
    }
}

/// A device's trouble on a phone as one line: its title and what follows,
/// each a sentence.
pub(crate) fn phone_line(device: Device, state: &MediaState) -> String {
    match phone_trouble(device, state) {
        (title, text) if text.is_empty() => format!("{title}."),
        (title, text) => format!("{title}. {text}"),
    }
}
