//! What a huddle says to a person who does not see it: who rings, waits at the door, comes or goes,
//! what a key switched and what went wrong, each told once from the view's root.
use view::design::{Results, Said, Told};
use view::prelude::*;
use view::{Div, Stateful};

use crate::words::{self, Device};
use crate::{Huddle, Screen, call, people, sharing};

/// What the huddle has told so far, and the result of the reader's last act.
#[derive(Default)]
pub(crate) struct Telling {
    pub(crate) results: Results,
    call: Told,
    rings: Told,
    knocks: Told,
    line: Told,
    trouble: Told,
    unheard: Told,
    door: Told,
    sharing: Told,
    recording: Told,
    rooms: Told,
}

pub(crate) fn told(view: &Huddle, touch: bool, cx: &App) -> [Stateful<Div>; 11] {
    let telling = &view.telling;
    let polite = |said: Option<String>| said.map(Said::polite);
    let alert = |said: Option<String>| said.map(Said::alert);
    let here = view.call.as_ref().map_or("", |call| call.id.as_str());
    let is_recording = view.mic_state.playback == Playback::Recording;
    [
        telling.results.told_in("huddle-told-results", cx),
        (telling.call).tells(format!("huddle-told-call/{here}"), moved(view), cx),
        (telling.rings).tells("huddle-told-rings", alert(ringing(view, touch)), cx),
        (telling.knocks).tells("huddle-told-knocks", polite(knocking(view)), cx),
        (telling.line).tells("huddle-told-line", line(view), cx),
        (telling.trouble).tells("huddle-told-trouble", alert(trouble(view, touch)), cx),
        (telling.unheard).tells("huddle-told-unheard", polite(unheard(view)), cx),
        (telling.door).tells("huddle-told-door", polite(at_the_door(view)), cx),
        (telling.sharing).tells(
            "huddle-told-sharing",
            sharing::is_on(view).then(|| Said::polite(say!(youre_sharing_your_screen))),
            cx,
        ),
        (telling.recording).tells(
            "huddle-told-recording",
            is_recording.then(|| Said::polite(say!(recording))),
            cx,
        ),
        (telling.rooms).tells("huddle-told-rooms", polite(rooms(view)), cx),
    ]
}

fn moved(view: &Huddle) -> Option<Said> {
    let call = view.call.as_ref()?;
    let moved = call.moved.as_ref()?;
    let name = view.name_read(moved.who)?;
    let said = match moved.what {
        call::Move::Came => words::came(&name, call.count_besides(moved.who) + 1),
        call::Move::Left => words::left(&name, call.count_besides(moved.who)),
        call::Move::Shares => words::shares(&name),
        call::Move::SharesNoMore => words::shares_no_more(&name),
        call::Move::AgentCame => words::agent_came(&name),
        call::Move::AgentLeft => words::agent_left(&name),
    };
    Some(Said::polite(said).numbered(moved.times))
}

fn ringing(view: &Huddle, touch: bool) -> Option<String> {
    let is_drawn = match view.screen {
        Screen::Entry => view.browses(),
        Screen::Check => touch || view.door.is_none(),
        Screen::Room => false,
    };
    let rings = view.rings();
    let ring = rings.first().filter(|_| is_drawn)?;
    let calling = words::calling(&view.name(ring.call.caller));
    let with = words::huddle_with(ring.call.people().count());
    Some(match with.is_empty() {
        true => calling,
        false => format!("{calling}, {with}"),
    })
}

fn knocking(view: &Huddle) -> Option<String> {
    let knocks = view.call.as_ref()?.knocks();
    let names: Option<Vec<String>> = knocks.iter().map(|who| view.name_read(*who)).collect();
    words::knocking(&names?)
}

fn line(view: &Huddle) -> Option<Said> {
    let in_room = view.screen == Screen::Room;
    let said = match in_room {
        true => view.network(),
        false => view.note(),
    };
    let waits = in_room && !view.noting();
    said.map(|said| match waits {
        true => Said::polite(said),
        false => Said::alert(said),
    })
}

fn trouble(view: &Huddle, touch: bool) -> Option<String> {
    let is_drawn = match view.screen {
        Screen::Entry => false,
        Screen::Check => view.door.is_none(),
        Screen::Room => true,
    };
    let said: Vec<&str> = [Device::Microphone, Device::Camera]
        .into_iter()
        .filter(|device| is_drawn && view.troubled(*device))
        .map(|device| match touch {
            true => words::phone_trouble(device, view.state(device)).0,
            false => words::trouble(device, view.state(device)).0,
        })
        .collect();
    (!said.is_empty()).then(|| said.join(". "))
}

fn unheard(view: &Huddle) -> Option<String> {
    let call = view.call.as_ref()?;
    let lost = call
        .people
        .iter()
        .filter(|(_, person)| people::is_lost(&person.voice));
    let names: Option<Vec<String>> = lost.map(|(who, _)| view.name_read(*who)).collect();
    words::unheard_people(&names?)
}

fn at_the_door(view: &Huddle) -> Option<String> {
    let door = view.door.as_ref()?;
    let (title, line) = words::at_the_door(door.stage, &view.name_read(door.caller)?);
    Some(match line.is_empty() {
        true => title,
        false => format!("{}. {line}", title.trim_end_matches('.')),
    })
}

fn rooms(view: &Huddle) -> Option<String> {
    let rooms = view.entry.rooms.as_ref().filter(|_| view.browses())?;
    let is_reading =
        rooms.is_loading() || rooms.is_reading_more() || view.entry.still_reads_yours();
    let is_refused = rooms.failed().or(rooms.refused()).is_some();
    match (is_reading, is_refused) {
        (true, _) => Some(say!(reading_public_huddles).to_owned()),
        (false, true) => None,
        (false, false) => Some(view.entry.public_said()),
    }
}
