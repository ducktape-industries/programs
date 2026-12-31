//! What the view says, once: every sentence the phone's tree shows, and
//! each one the desktop's tree shows too (the trouble a piece reports, the
//! names of the toggles, what a device list and a picker say, the room's
//! words). A sentence only the desktop says stays in its tree.
pub(crate) use huddle_contract::told::{asking_to_join, calling, rung_about};
use view::prelude::*;

use crate::spot::Spot;
use crate::{DoorStage, Kind, RECORD_SECONDS, Which};

/// Which piece a trouble line speaks of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Device {
    Camera,
    Microphone,
}

pub(crate) fn public_rooms(to_join: usize, is_in_one: bool) -> String {
    match (to_join, is_in_one) {
        (0, false) => say!(no_public_huddles_right_now).to_owned(),
        (0, true) => say!(no_other_public_huddles_right).to_owned(),
        (count, _) => say!(count_of_public_huddles, count),
    }
}

pub(crate) fn join_room(title: &str) -> String {
    say!(join_title, title)
}
pub(crate) fn room_title(title: Option<&str>, creator: &str) -> String {
    match title {
        Some(title) => say!(title_by_creator, title, creator),
        None => say!(creator_s_huddle, creator),
    }
}

/// The title of the room's window. The app says the program's name before it, so a huddle with no name
/// of its own (`called`) says who is in it alone.
pub(crate) fn in_the_room(called: Option<&str>, people: usize) -> String {
    match (called, people) {
        (Some(called), 0 | 1) => say!(called_just_you, called),
        (Some(called), people) => format!("{called} \u{b7} {people}"),
        (None, 0 | 1) => say!(just_you).to_owned(),
        (None, people) => say!(people_here, people),
    }
}

/// After your name while the picture is mirrored.
pub(crate) const MIRRORED: Words = crate::sentences::mirrored;

pub(crate) fn level(speaking: bool) -> &'static str {
    match speaking {
        true => say!(hears_you),
        false => say!(quiet),
    }
}

/// Why the last speaker test did not sound, as the host said.
pub(crate) fn test_failed(why: &str) -> String {
    say!(test_failed_why, why = design::clause(why))
}

/// Why the speaker did not play a recording or the live loop, as the host said.
pub(crate) fn unheard(why: &str) -> String {
    say!(nothing_played_why, why)
}

pub(crate) fn start_at(spot: &Spot) -> String {
    match (spot.room(), spot.title()) {
        (Some(place), _) if place.thread.is_some() => say!(start_huddle_in_thread).to_owned(),
        (Some(_), _) => say!(start_huddle_in_room).to_owned(),
        (None, Some(thing)) => say!(start_huddle_on_thing, thing),
        (None, None) => say!(start_huddle).to_owned(),
    }
}

pub(crate) fn join_at(spot: &Spot) -> String {
    match (spot.room(), spot.title()) {
        (Some(place), _) if place.thread.is_some() => say!(join_huddle_in_thread).to_owned(),
        (Some(_), _) => say!(join_huddle_in_room).to_owned(),
        (None, Some(thing)) => say!(join_huddle_on_thing, thing),
        (None, None) => say!(join_huddle).to_owned(),
    }
}

pub(crate) fn return_to(caller: &str) -> String {
    say!(return_to_caller_s_huddle, caller)
}

/// The room says when no one else is in it: Invite rings people, and a
/// call's link brings them to its door.
pub(crate) fn solo(call: bool) -> &'static str {
    match call {
        false => say!(only_you_are_here_invite),
        true => say!(only_you_are_here_invite_someone),
    }
}

pub(crate) fn open_settings(device: Device) -> String {
    match device {
        Device::Camera => say!(open_settings_for_camera).to_owned(),
        Device::Microphone => say!(open_settings_for_microphone).to_owned(),
    }
}

pub(crate) fn try_again(device: Device) -> String {
    match device {
        Device::Camera => say!(try_again_with_camera).to_owned(),
        Device::Microphone => say!(try_again_with_microphone).to_owned(),
    }
}

pub(crate) fn keep_off(device: Device) -> String {
    match device {
        Device::Camera => say!(keep_camera_off).to_owned(),
        Device::Microphone => say!(keep_microphone_off).to_owned(),
    }
}

/// The room's clock, and who is in the room.
pub(crate) fn in_room(clock: &str, people: usize) -> String {
    match people {
        0 | 1 => say!(clock_only_you, clock),
        people => format!("{clock} \u{b7} {people}"),
    }
}

/// Over the names of everyone in the room.
pub(crate) fn everyone(people: usize) -> String {
    say!(in_this_huddle_people, people)
}

/// The count by the bar's people glyph, as a reader hears it.
pub(crate) fn in_the_huddle(people: usize) -> String {
    say!(people_in_huddle, people)
}

/// The chip past the stage: the people not on it.
pub(crate) fn more(people: usize) -> String {
    format!("+{people}")
}

/// The same chip, as a reader hears it.
pub(crate) fn more_in_the_huddle(people: usize) -> String {
    say!(people_more_in_huddle, people)
}

// ---------- the call ----------

/// An account identity names nothing for.
pub(crate) fn account(number: u64) -> String {
    say!(account_number, number)
}

pub(crate) fn answer(caller: &str) -> String {
    say!(answer_caller, caller)
}
pub(crate) fn decline(caller: &str) -> String {
    say!(decline_caller, caller)
}

pub(crate) fn rung(names: &[String]) -> Option<String> {
    listed(names).map(|names| say!(calling_name, name = names))
}

pub(crate) fn came(name: &str, people: usize) -> String {
    say!(name_joined_people, name, people = in_the_huddle(people))
}
pub(crate) fn left(name: &str, people: usize) -> String {
    match people {
        0 | 1 => say!(name_left_only_you_are, name),
        people => say!(name_left_people, name, people = in_the_huddle(people)),
    }
}
pub(crate) fn shares(name: &str) -> String {
    say!(name_is_sharing_their_screen, name)
}
pub(crate) fn shares_no_more(name: &str) -> String {
    say!(name_stopped_sharing, name)
}
pub(crate) fn agent_came(caller: &str) -> String {
    say!(caller_s_agent_joined, caller)
}
pub(crate) fn agent_left(caller: &str) -> String {
    say!(caller_s_agent_left, caller)
}

fn listed(names: &[String]) -> Option<String> {
    let (last, rest) = names.split_last()?;
    Some(match rest.is_empty() {
        true => last.clone(),
        false => say!(rest_and_last, rest = rest.join(", "), last),
    })
}

pub(crate) fn unheard_people(names: &[String]) -> Option<String> {
    listed(names).map(|names| say!(you_cant_hear_names, names))
}

// ---------- an agent's voice ----------

/// An agent someone called, as its line says it: who called it, and how
/// long it has spoken.
pub(crate) fn voice_of(caller: &str, spoken: &str) -> String {
    say!(agent_called_by_caller_spoken, caller, spoken)
}

pub(crate) fn agent_failed(why: &str) -> String {
    say!(couldnt_call_your_agent_why, why)
}

/// Your agent's call ended, in the host's words.
pub(crate) fn voice_ended(why: &str) -> String {
    say!(agent_left_why, why)
}

pub(crate) fn said_by(speaker: &str, said: &str) -> String {
    format!("{speaker}: {said}")
}

// ---------- the door ----------

pub(crate) fn let_in(name: &str) -> String {
    say!(let_in_name, name)
}
pub(crate) fn turn_away(name: &str) -> String {
    say!(turn_away_name, name)
}
pub(crate) fn was_let_in(name: &str) -> String {
    say!(name_let_in, name)
}
pub(crate) fn was_turned_away(name: &str) -> String {
    say!(name_turned_away, name)
}

pub(crate) fn knocking(names: &[String]) -> Option<String> {
    match names {
        [one] => Some(asking_to_join(one)),
        several => listed(several).map(|names| say!(names_are_asking_to_join, names)),
    }
}

/// What the knocker's screen says at each stage: a title and the line
/// under it.
pub(crate) fn at_the_door(stage: DoorStage, caller: &str) -> (String, &'static str) {
    match stage {
        DoorStage::Asking => (say!(caller_is_in_call, caller), say!(you_were_not_asked_in)),
        DoorStage::Waiting => (
            say!(waiting_for_someone_to_let).into(),
            say!(people_in_call_see_you),
        ),
        DoorStage::TurnedAway => (say!(you_were_not_let_in).into(), ""),
        DoorStage::NoAnswer => (say!(no_one_answered).into(), say!(ask_again_or_come_back)),
    }
}

/// A call refused by the program or the node, said in the room.
pub(crate) fn call_trouble(why: &str) -> String {
    say!(call_did_not_go_through, why)
}

/// How a thing asked for stands already, as the program told it.
pub(crate) fn stands(how: &str) -> String {
    format!("{}.", design::capital(how))
}

/// A kind of device, as its picker's label and its group in a menu say it.
pub(crate) fn kind(kind: Kind) -> &'static str {
    match kind {
        Kind::Camera => say!(camera),
        Kind::Microphone => say!(microphone),
        Kind::Speaker => say!(speaker),
        Kind::Person => say!(people),
    }
}

/// A device menu's name.
pub(crate) fn menu(which: Which) -> &'static str {
    match which {
        Which::Kind(of) => kind(of),
        Which::Sound => say!(microphone_and_speaker),
        Which::Routes => say!(play_sound_through),
        Which::Invite => say!(invite_people),
        Which::Here => say!(in_this_huddle),
    }
}

pub(crate) fn muted_now(muted: bool) -> &'static str {
    match muted {
        true => say!(muted),
        false => say!(unmuted),
    }
}
pub(crate) fn camera_now(off: bool) -> &'static str {
    match off {
        true => say!(camera_off),
        false => say!(camera_on),
    }
}

pub(crate) fn room_keys(
    microphone: Option<String>,
    talk: Option<String>,
    camera: Option<String>,
) -> String {
    each_key([
        (microphone, say!(mutes_you)),
        (talk, say!(lets_you_talk_while_held)),
        (camera, say!(turns_your_camera_on_and)),
    ])
}

fn each_key<const N: usize>(does: [(Option<String>, &str); N]) -> String {
    let keyed = does.into_iter().filter_map(|(key, does)| {
        let key = match key?.as_str() {
            "+" => say!(plus).to_owned(),
            "-" => say!(minus).to_owned(),
            key => key.to_owned(),
        };
        Some(say!(key_does, key, does))
    });
    keyed.collect::<Vec<_>>().join(", ")
}

pub(crate) fn screen_of(name: &str) -> String {
    say!(name_s_screen, name)
}

pub(crate) fn point_at(name: &str, touch: bool) -> String {
    match touch {
        true => say!(hold_and_draw_on_name, name),
        false => say!(point_at_name_s_screen, name),
    }
}

pub(crate) fn pointing_keys(
    closer: Option<String>,
    further: Option<String>,
    whole: Option<String>,
) -> String {
    let looks = each_key([
        (closer, say!(looks_closer)),
        (further, say!(looks_further)),
        (whole, say!(shows_it_whole)),
    ]);
    say!(arrow_keys_move_your_pointer, looks)
}

pub(crate) fn zoomed(times: f32) -> String {
    say!(zoom_times, times = format_args!("{:.0}", times * 100.))
}

/// Record and play back, as its control says it: to start, or to stop
/// the recording or the playback under way.
pub(crate) fn record(playback: &Playback) -> String {
    match playback {
        Playback::Idle => say!(record_and_play_back, seconds = RECORD_SECONDS),
        Playback::Recording => say!(stop).into(),
        Playback::Playing => say!(stop_playback).into(),
    }
}

/// The line under Record: what waits for the microphone, what the
/// recording does, or what it is for. A recording's countdown stands right
/// after it, so there it ends with the dot between them.
pub(crate) fn record_line(muted: bool, playback: &Playback) -> String {
    match playback {
        _ if muted => say!(unmute_to_test_your_microphone).to_owned(),
        Playback::Recording => format!("{} \u{b7}\u{a0}", say!(recording_say_something)),
        Playback::Playing => say!(playing_it_back).to_owned(),
        Playback::Idle => say!(hear_how_you_sound_to).to_owned(),
    }
}

/// Joining with a device that is missing.
pub(crate) fn join_without(device: Device) -> &'static str {
    match device {
        Device::Camera => say!(join_without_camera),
        Device::Microphone => say!(join_without_microphone),
    }
}

// ---------- the phone's own ----------

/// The check's sections.
pub(crate) const SOUND: Words = crate::sentences::sound;

/// The sound control, named with the route once it is read.
pub(crate) fn sound(route: Option<&str>) -> String {
    match route {
        Some(route) => format!("{SOUND}: {route}"),
        None => SOUND.to_string(),
    }
}

pub(crate) fn hear_myself_line(route: Option<AudioKind>) -> &'static str {
    match route {
        Some(AudioKind::Headphones | AudioKind::Earpiece | AudioKind::Other) => {
            say!(hear_your_own_microphone_as)
        }
        Some(AudioKind::Speaker) | None => say!(needs_headphones_speaker_would_howl),
    }
}

/// The flip, by the camera it switches to.
pub(crate) fn flip(to: Facing) -> &'static str {
    match to {
        Facing::Back => say!(switch_to_back_camera),
        _ => say!(switch_to_front_camera),
    }
}

// ---------- troubles ----------

/// What a trouble is called where both designs call it the same: a
/// refused, busy or failed device.
fn called(device: Device, status: &MediaStatus) -> &'static str {
    let camera = device == Device::Camera;
    let either = |of_camera, of_microphone| if camera { of_camera } else { of_microphone };
    match status {
        MediaStatus::Denied => either(say!(camera_access_is_off), say!(microphone_access_is_off)),
        MediaStatus::Busy => either(
            say!(another_app_is_using_camera),
            say!(another_app_is_using_microphone),
        ),
        _ => either(say!(camera_did_not_start), say!(microphone_did_not_start)),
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
    match state.status {
        MediaStatus::Denied => {
            let fix = match camera {
                true => say!(check_permissions_or_camera_portal),
                false => say!(check_permissions_or_sound_settings),
            };
            let fix = detail_or(state, fix);
            let why = match (state.opens_settings, camera) {
                (true, true) => say!(ducktape_is_not_allowed_camera),
                (true, false) => say!(ducktape_is_not_allowed_microphone),
                (false, true) => say!(your_system_refused_camera),
                (false, false) => say!(your_system_refused_microphone),
            };
            (called(device, &state.status), format!("{why} {fix}"))
        }
        MediaStatus::NoDevice => (
            if camera {
                say!(no_camera_found)
            } else {
                say!(no_microphone_found)
            },
            say!(plug_one_in_then_try).into(),
        ),
        MediaStatus::Gone => (
            if camera {
                say!(camera_went_away)
            } else {
                say!(microphone_went_away)
            },
            detail_or(
                state,
                match camera {
                    true => {
                        say!(it_was_unplugged_or_its)
                    }
                    false => {
                        say!(it_was_unplugged_or_its_driver)
                    }
                },
            ),
        ),
        MediaStatus::Busy => (
            called(device, &state.status),
            say!(close_it_browser_tab_zoom).into(),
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
                say!(ducktape_is_not_allowed_to_use),
                say!(allow_it_in_settings_then),
            )
            .into(),
        ),
        MediaStatus::Busy => (
            called(device, &state.status),
            either(say!(close_it_then_try_again), "").into(),
        ),
        MediaStatus::Gone => (
            either(say!(camera_stopped), say!(microphone_stopped)),
            detail_or(state, either(say!(phone_call_or_another_app), "")),
        ),
        MediaStatus::NoDevice => (
            either(
                say!(no_camera_on_this_device),
                say!(no_microphone_on_this_device),
            ),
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
