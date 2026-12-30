//! What an agent hears of each room is its choice there, kept by whoever keeps the conversations:
//! its `listen` seeds each room it names once with every message (`help-*` every open room of
//! chat whose id starts `help-`). Whoever writes an agent's settings file is told what the agent hears so.
use ::program::{Error, ExecCtx, QueryCtx, unexpected_reply};
use identity_contract::AccountNumber;
use messaging_trait::{Address, Hears, Resource, Which};
use serde_json::json;
use store::PageRequest;

use crate::agents::Agent;
use crate::calls::refusal;
use crate::state::SEEDED;
use crate::turns::append;
use crate::{Body, ThreadRow};

const TOLD: u64 = 20;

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
    let unseeded = |channel: &String| !SEEDED.has(ctx, &(agent, channel.clone()));
    let mut rooms = Vec::new();
    for channel in listen.iter().filter(|entry| !entry.ends_with('*')) {
        if unseeded(channel)
            && crate::messages::is_there(ctx, &crate::rooms::address_of(channel)?.resource)?
        {
            rooms.push(channel.clone());
        }
    }
    for starts in listen.iter().filter_map(|entry| entry.strip_suffix('*')) {
        for id in rooms_under(ctx, starts)? {
            let unlisted = !rooms.contains(&id) && unseeded(&id);
            if unlisted {
                rooms.push(id);
            }
        }
    }
    for channel in rooms {
        if hears(ctx, agent, &channel)? == Hears::Unchosen {
            tell(ctx, agent, &channel, true)?;
        }
        SEEDED.insert(ctx, &(agent, channel));
    }
    Ok(())
}

fn rooms_under(ctx: &QueryCtx, starts: &str) -> Result<Vec<String>, Error> {
    let mut rooms = Vec::new();
    if ctx.code_of(chat_contract::PROGRAM)?.is_none() {
        return Ok(rooms);
    }
    let mut page = PageRequest::every();
    loop {
        let asked = chat_contract::Query::RoomsUnder {
            starts: starts.to_owned(),
            page: page.clone(),
        };
        let found = match ctx.query(chat_contract::PROGRAM, &asked)? {
            chat_contract::Reply::RoomNames(found) => found,
            other => {
                return Err(unexpected_reply(
                    chat_contract::PROGRAM,
                    "RoomsUnder",
                    &other,
                ));
            }
        };
        rooms.extend(found.items.into_iter().map(|room| room.id));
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
    let resource = crate::rooms::address_of(channel)?.resource;
    crate::messages::listen(ctx, agent, &resource, listening)
}

/// Ends the watch conversations kept on a room for an agent that waited for a message there.
pub(crate) fn unwatch(ctx: &ExecCtx, agent: AccountNumber, channel: &str) -> Result<(), Error> {
    use conversations_contract::{Op, PROGRAM, Query, Reply};
    let named = crate::rooms::address_of(channel)?.resource;
    let resource = crate::place_names::now_named(ctx, &named)?;
    let asked = Query::Access {
        resource: resource.clone(),
    };
    let is_known_there = matches!(ctx.query(PROGRAM, &asked), Ok(Reply::Access(Some(_))));
    if is_known_there {
        let op = Op::Watch {
            resource,
            watching: false,
        };
        ctx.emit_as(agent, PROGRAM, &op, ::program::Reply::None);
    }
    Ok(())
}

fn hears(ctx: &QueryCtx, agent: AccountNumber, channel: &str) -> Result<Hears, Error> {
    let resource = crate::rooms::address_of(channel)?.resource;
    let hearers = crate::messages::hearers(ctx, &resource, Which::These(vec![agent]))?;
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
            "listen names {entry}, which is read as each turn of the agent begins: a room opened later is heard from its next turn on, and until then only what tags the agent there reaches it"
        )
    }));
    said.push(match writer {
        Some(agent) => what_it_hears(ctx, agent, heard),
        None => what_one_would_hear(&heard),
    });
    said
}

fn what_it_hears(ctx: &QueryCtx, agent: AccountNumber, by_listen: Vec<String>) -> String {
    let chosen = match listened(ctx, agent) {
        Ok(chosen) => chosen,
        Err(refused) => {
            return format!(
                "Which rooms you listen in does not read now: {}",
                refusal(&refused)
            );
        }
    };
    let named: Vec<Resource> = (by_listen.iter())
        .filter_map(|entry| Some(crate::rooms::address_of(entry).ok()?.resource))
        .collect();
    let mut rooms: Vec<String> = (chosen.items.iter())
        .filter(|place| !named.contains(place))
        .map(|place| called(ctx, place))
        .collect();
    rooms.extend(by_listen);
    if chosen.next.is_some() {
        rooms.push("others, which conversations' Listening lists".to_owned());
    }
    let rooms = match rooms.is_empty() {
        true => "none yet".to_owned(),
        false => rooms.join(", "),
    };
    let listen_there = json!({
        "program": conversations_contract::PROGRAM,
        "op": { "listen": { "resource": chat_contract::room("<the room's id>"), "listening": true } },
    });
    format!(
        "You hear every message of a direct room with you, of a place a conversation of yours is bound to, and of what you listen to: {rooms}. In any other room you hear only what tags you or answers you, so what this file says of things people write there does nothing until you listen there. Is it about such a room (chat_channels lists them)? Then send network_call {listen_there} now"
    )
}

fn what_one_would_hear(by_listen: &[String]) -> String {
    let named = match by_listen.is_empty() {
        true => "none".to_owned(),
        false => by_listen.join(", "),
    };
    format!(
        "An agent run from this file hears every message of a direct room with it and of the rooms it listens in, and listen above names {named}. In any other room it hears only what tags it or answers it, so what this file says of things people write there does nothing until the room's id stands in listen, or, once the agent has chosen for itself there, its manager sends conversations' ChooseForMany"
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
    let resource = crate::rooms::address_of(entry)?.resource;
    if !crate::messages::is_there(ctx, &resource)? {
        return Ok(Some(
            "no room has that id yet, and here a room goes by its id, not its name (chat_channels lists both)"
                .to_owned(),
        ));
    }
    let Some(agent) = agent else {
        return Ok(None);
    };
    let is_to_be_seeded = !SEEDED.has(ctx, &(agent, entry.to_owned()));
    Ok(match hears(ctx, agent, entry)? {
        Hears::Listens | Hears::Whole => None,
        Hears::Unchosen if is_to_be_seeded => None,
        Hears::Unchosen | Hears::Mentions | Hears::Off => {
            Some("what was chosen there since stands over this file".to_owned())
        }
    })
}

fn listened(ctx: &QueryCtx, agent: AccountNumber) -> Result<store::PageResponse<Resource>, Error> {
    use conversations_contract::{PROGRAM, Query, Reply};
    let asked = Query::Listening {
        account: agent,
        page: PageRequest::resume(None, TOLD),
    };
    match ctx.query(PROGRAM, &asked)? {
        Reply::Listening(chosen) => Ok(chosen),
        other => Err(unexpected_reply(PROGRAM, "Listening", &other)),
    }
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
