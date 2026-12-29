//! What an agent hears of each room is its choice there, kept by whoever keeps the conversations:
//! its `listen` seeds each room it names once with every message (`j-*` every open room of chat
//! whose id starts `j-`).
use ::program::{Error, ExecCtx, QueryCtx, unexpected_reply};
use identity_contract::AccountNumber;
use messaging_trait::{Hears, Which};
use store::PageRequest;

use crate::agents::Agent;
use crate::calls::refusal;
use crate::state::SEEDED;
use crate::turns::append;
use crate::{Body, ThreadRow};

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
