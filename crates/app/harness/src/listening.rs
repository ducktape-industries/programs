//! What an agent hears of each room is its choice there, kept by whoever keeps the conversations:
//! its `listen` has it listen in each room it names, once (`help-*` in every open room whose id starts
//! `help-`). Rooms there already are settled as the agent's turn begins (`seed`), one opened later as
//! something is first said in it, in a run before the one that settles who hears that (`settle`).
//! Whoever writes an agent's settings file is told what the agent hears so.
use std::collections::BTreeSet;

use ::program::within::{ask, filled_by, filler};
use ::program::{Ctx, Error, ExecCtx, QueryCtx, unexpected_reply};
use harness_contract::rooms::{self, room};
use identity_role::AccountNumber;
use messaging_trait::{Address, Hears, Op, Resource, Which};

use crate::turn::UNTAGGED_IN_A_ROOM;
use rooms_trait::{By, Query, Reply};
use store::PageRequest;

use crate::agents::Agent;
use crate::calls::refusal;
use crate::place_names::room_named;
use crate::state::{LISTENS_LATER, SEEDED};
use crate::turns::append;
use crate::{Body, ThreadRow};

const TOLD: usize = 20;

pub(crate) fn seed(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    agent: &Agent,
    listen: &[String],
) -> Result<(), Error> {
    if let Err(error) = seed_unset_listening_choices(ctx, agent.number, listen) {
        let text = format!(
            "the channels the agent's configuration names to listen to were not seeded: {}",
            refusal(&error)
        );
        append(ctx, thread, Body::Notice { text })?;
    }
    Ok(())
}

fn seed_unset_listening_choices(
    ctx: &ExecCtx,
    agent: AccountNumber,
    listen: &[String],
) -> Result<(), Error> {
    let kept = LISTENS_LATER.scan(ctx, LISTENS_LATER.prefix_of(&agent))?;
    let kept: BTreeSet<String> = kept.into_iter().map(|(_, entry)| entry).collect();
    let mut rooms = Vec::new();
    let mut later = BTreeSet::new();
    for entry in listen {
        if let Some(starts) = entry.strip_suffix('*') {
            if !kept.contains(entry) {
                rooms.extend(rooms_under(ctx, starts)?);
            }
            later.insert(entry.clone());
            continue;
        }
        let channel = room_named(ctx, entry)?;
        match crate::messages::is_there(ctx, &crate::timelines::address_of(&channel)?.resource)? {
            true => rooms.push(channel),
            false => {
                later.insert(entry.clone());
            }
        }
    }
    for gone in kept.difference(&later) {
        LISTENS_LATER.remove(ctx, &(agent, gone.clone()));
    }
    for new in later.difference(&kept) {
        LISTENS_LATER.insert(ctx, &(agent, new.clone()));
    }
    for channel in rooms {
        listens_unless_it_chose(ctx, agent, channel)?;
    }
    Ok(())
}

/// The agents that act whose `listen`, as it was last read, names the room while neither it nor the agent's
/// own choice has settled yet what the agent hears there, each with the entry that names it. `place` as the
/// rows name it.
pub(crate) fn unsettled(
    ctx: &QueryCtx,
    place: &Resource,
) -> Result<Vec<(AccountNumber, String)>, Error> {
    let channel = rooms::of(&Address::of(place.clone()));
    if rooms_trait::direct::is_direct(&channel) {
        return Ok(Vec::new());
    }
    let mut unsettled = Vec::new();
    for (agent, entry) in LISTENS_LATER.all(ctx)? {
        let names_it = match entry.strip_suffix('*') {
            Some(starts) => rooms::id_of(place).is_some_and(|id| id.starts_with(starts)),
            None => room_named(ctx, &entry)? == channel,
        };
        let is_open = names_it && !SEEDED.has(ctx, &(agent, channel.clone()));
        if is_open && crate::agents::running(ctx, agent)?.is_some() {
            unsettled.push((agent, entry));
        }
    }
    Ok(unsettled)
}

/// Has each of them listen in the room, by a call of its own that has landed as this ends, so that whoever
/// asks next who hears the room is told of it. One refused leaves that agent alone as it was. The settings
/// files are read as they are now, so their caller has taken those that changed (`copies::ready`).
pub(crate) async fn settle(ctx: &Ctx, place: &Resource) -> Result<(), Error> {
    let channel = rooms::of(&Address::of(place.clone()));
    for (agent, entry) in unsettled(ctx, place)? {
        let Some(settings) = crate::agents::settings_of(ctx, agent)? else {
            continue;
        };
        if !settings.listen.contains(&entry) {
            LISTENS_LATER.remove(ctx, &(agent, entry));
            continue;
        }
        let listens = match hears(ctx, agent, &channel)? {
            Hears::Unchosen => crate::messages::listens(ctx, agent, place).await,
            Hears::Listens | Hears::Whole | Hears::Mentions | Hears::Off => Ok(()),
        };
        if listens.is_ok() {
            SEEDED.insert(ctx, &(agent, channel.clone()));
        }
    }
    Ok(())
}

fn listens_unless_it_chose(
    ctx: &ExecCtx,
    agent: AccountNumber,
    channel: String,
) -> Result<(), Error> {
    let row = (agent, channel);
    if SEEDED.has(ctx, &row) {
        return Ok(());
    }
    if hears(ctx, agent, &row.1)? == Hears::Unchosen {
        tell(ctx, agent, &row.1, true)?;
    }
    SEEDED.insert(ctx, &row);
    Ok(())
}

/// The open rooms whose id begins so but for direct ones, none where no program keeps rooms.
fn rooms_under(ctx: &QueryCtx, starts: &str) -> Result<Vec<String>, Error> {
    let mut rooms = Vec::new();
    if filled_by::<rooms_trait::Op>(ctx).is_none() {
        return Ok(rooms);
    }
    let mut page = PageRequest::every();
    loop {
        let asked = Query::Named {
            starts: starts.to_owned(),
            by: By::Id,
            page: page.clone(),
        };
        let found = match ask::<rooms_trait::Op>(ctx, &asked)? {
            Reply::Rooms(found) => found,
            other => return Err(unexpected_reply(rooms_trait::NAME, "Named", &other)),
        };
        let ids = found.items.into_iter().map(|room| room.id);
        rooms.extend(ids.filter(|id| !rooms_trait::direct::is_direct(id)));
        if found.next.is_none() {
            return Ok(rooms);
        }
        page.after = found.next;
    }
}

pub(crate) fn tell(
    ctx: &ExecCtx,
    agent: AccountNumber,
    channel: &str,
    listening: bool,
) -> Result<(), Error> {
    let resource = crate::timelines::address_of(channel)?.resource;
    crate::messages::listen(ctx, agent, &resource, listening)
}

fn hears(ctx: &QueryCtx, agent: AccountNumber, channel: &str) -> Result<Hears, Error> {
    hears_at(ctx, agent, &crate::timelines::address_of(channel)?.resource)
}

fn hears_at(ctx: &QueryCtx, agent: AccountNumber, resource: &Resource) -> Result<Hears, Error> {
    let hearers = crate::messages::hearers(ctx, resource, Which::These(vec![agent]))?;
    let its = hearers.into_iter().find(|(account, _)| *account == agent);
    Ok(its.map_or(Hears::Unchosen, |(_, hears)| hears))
}

/// What an agent run from a settings file whose `listen` is this hears, as whoever writes the file is
/// told it: `writer` where that is the agent itself. A rule on what is said where the agent hears
/// nothing never comes into force, and nothing else says so.
pub(crate) fn of_a_file(
    ctx: &QueryCtx,
    writer: Option<AccountNumber>,
    listen: &[String],
) -> Vec<String> {
    let mut said = Vec::new();
    let mut heard = Vec::new();
    for entry in listen {
        let why = does_nothing(ctx, writer, entry);
        match why.unwrap_or_else(|refused| Some(refusal(&refused))) {
            Some(why) => said.push(format!("listen names {entry} to no effect: {why}")),
            None => heard.push(entry.clone()),
        }
    }
    said.extend(heard.iter().filter(|entry| entry.ends_with('*')).map(|entry| {
        format!(
            "listen names {entry}, which is read as each turn of the agent begins: from its next turn on it hears the rooms there are, and one opened after that from the first word in it"
        )
    }));
    said.push(match writer {
        Some(agent) => what_it_hears(ctx, agent, heard),
        None => what_one_would_hear(&heard),
    });
    said
}

fn what_it_hears(ctx: &QueryCtx, agent: AccountNumber, by_listen: Vec<String>) -> String {
    let (chosen, are_there_others) = match listened(ctx, agent) {
        Ok(chosen) => chosen,
        Err(refused) => {
            return format!(
                "Which rooms you listen in does not read now: {}",
                refusal(&refused)
            );
        }
    };
    let named: Vec<Resource> = (by_listen.iter())
        .filter_map(|entry| room_named(ctx, entry).ok())
        .filter_map(|channel| Some(crate::timelines::address_of(&channel).ok()?.resource))
        .collect();
    let mut rooms: Vec<String> = (chosen.iter())
        .filter(|place| !named.contains(place))
        .map(|place| called(ctx, place))
        .collect();
    rooms.extend(by_listen);
    if are_there_others {
        rooms.push("others".to_owned());
    }
    let rooms = match rooms.is_empty() {
        true => "none yet".to_owned(),
        false => rooms.join(", "),
    };
    let listens = match to_listen(ctx) {
        Some(call) => format!("send network_call {call} now"),
        None => "listen there now".to_owned(),
    };
    format!(
        "You hear what people write in a direct room with you, in a place a conversation of yours is bound to, and where you listen: {rooms}. Where other agents hear too, what tags one of them reaches that one alone, and {UNTAGGED_IN_A_ROOM}. In any other room you hear only what tags you or answers you, so what this file says of things people write there does nothing until you listen there. Is it about such a room (network_search finds one by its name)? Then {listens}"
    )
}

/// The op by which an agent listens in a room, as it sends it.
fn to_listen(ctx: &QueryCtx) -> Option<String> {
    let keeper = filler::<Op>(ctx).ok()?;
    let listen = Op::Listen {
        resource: crate::place_names::now_named(ctx, &room("<the room's id>")).ok()?,
        listening: true,
    };
    let own = deeds_trait::in_its_own(ctx, &keeper, &listen).ok()?;
    crate::tools::sign::call_to_copy(ctx, &keeper, &own)
}

fn what_one_would_hear(by_listen: &[String]) -> String {
    let named = match by_listen.is_empty() {
        true => "none".to_owned(),
        false => by_listen.join(", "),
    };
    format!(
        "An agent run from this file hears what people write in a direct room with it and in the rooms it listens in, and listen above names {named}. Where other agents hear too, what tags one of them reaches that one alone, and {UNTAGGED_IN_A_ROOM}. In any other room it hears only what tags it or answers it, so what this file says of things people write there does nothing until the room's id stands in listen, or, once the agent has chosen for itself there, its manager chooses for it there"
    )
}

// why a room's name in `listen` has the agent hear nothing by it
fn does_nothing(
    ctx: &QueryCtx,
    agent: Option<AccountNumber>,
    entry: &str,
) -> Result<Option<String>, Error> {
    if entry.ends_with('*') {
        return Ok(None);
    }
    let channel = room_named(ctx, entry)?;
    let resource = crate::timelines::address_of(&channel)?.resource;
    if !crate::messages::is_there(ctx, &resource)? {
        return Ok(Some(
            "no room has that id yet, so nothing is heard by it until one opens under it. Here a room goes by its id, not its name (network_search answers a room's link, which ends in its id)"
                .to_owned(),
        ));
    }
    let Some(agent) = agent else {
        return Ok(None);
    };
    let heard = hears(ctx, agent, &channel)?;
    let is_to_be_seeded = !SEEDED.has(ctx, &(agent, channel));
    Ok(match heard {
        Hears::Listens | Hears::Whole => None,
        Hears::Unchosen if is_to_be_seeded => None,
        Hears::Unchosen | Hears::Mentions | Hears::Off => {
            Some("what was chosen there since stands over this file".to_owned())
        }
    })
}

/// Where the agent listens by its own choice, the first `TOLD` of them, and whether there
/// may be others.
fn listened(ctx: &QueryCtx, agent: AccountNumber) -> Result<(Vec<Resource>, bool), Error> {
    let heard = messaging_trait::heard_by(ctx, agent, PageRequest::every())?;
    let mut chosen = Vec::new();
    for place in heard.items {
        if chosen.len() == TOLD {
            return Ok((chosen, true));
        }
        let place = crate::place_names::resource(ctx, place)?;
        if hears_at(ctx, agent, &place)? == Hears::Listens {
            chosen.push(place);
        }
    }
    Ok((chosen, heard.next.is_some()))
}

fn called(ctx: &QueryCtx, place: &Resource) -> String {
    let described = crate::messages::described(ctx, &Address::of(place.clone()));
    let label = described
        .ok()
        .flatten()
        .and_then(|described| described.label);
    let id = &place.id;
    match label.filter(|label| label.title != *id) {
        Some(label) => format!("{id} ({})", label.title),
        None => id.clone(),
    }
}
