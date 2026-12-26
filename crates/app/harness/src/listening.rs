//! What an agent hears of each chat room is its choice there, in chat: its `listen` seeds
//! each room it names once with every message (`j-*` every open room whose id starts `j-`), and a
//! watch it kept on a room (`Op::Watch`) ends without moving that choice.
use ::program::{Error, ExecCtx, QueryCtx, unexpected_reply};
use identity_contract::AccountNumber;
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
        if unseeded(channel) && exists(ctx, channel)? {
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
        if chosen(ctx, agent, &channel)? == (false, None) {
            tell(ctx, agent, &channel, true)?;
        }
        SEEDED.insert(ctx, &(agent, channel));
    }
    Ok(())
}

fn rooms_under(ctx: &QueryCtx, starts: &str) -> Result<Vec<String>, Error> {
    let mut rooms = Vec::new();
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
    let op = conversations_contract::Op::Listen {
        resource: crate::rooms::address_of(channel)?.resource,
        listening,
    };
    ctx.emit_as(
        agent,
        conversations_contract::PROGRAM,
        &op,
        ::program::Reply::None,
    );
    Ok(())
}

pub(crate) fn unwatch(ctx: &ExecCtx, agent: AccountNumber, channel: &str) -> Result<(), Error> {
    let resource = crate::rooms::address_of(channel)?.resource;
    let asked = conversations_contract::Query::Access {
        resource: resource.clone(),
    };
    let access = crate::place_names::ask(ctx, &asked);
    let is_known_there = matches!(access, Ok(conversations_contract::Reply::Access(Some(_))));
    if !is_known_there {
        return Ok(());
    }
    let op = conversations_contract::Op::Watch {
        resource,
        watching: false,
    };
    ctx.emit_as(
        agent,
        conversations_contract::PROGRAM,
        &op,
        ::program::Reply::None,
    );
    Ok(())
}

pub(crate) fn exists(ctx: &QueryCtx, channel: &str) -> Result<bool, Error> {
    let asked = chat_contract::Query::Channel {
        channel_id: channel.to_owned(),
    };
    match ctx.query(chat_contract::PROGRAM, &asked)? {
        chat_contract::Reply::Channel(found) => Ok(found.is_some()),
        other => Err(unexpected_reply(chat_contract::PROGRAM, "Channel", &other)),
    }
}

pub(crate) fn chosen(
    ctx: &QueryCtx,
    agent: AccountNumber,
    channel: &str,
) -> Result<(bool, Option<conversations_contract::Notices>), Error> {
    let asked = conversations_contract::Query::Chosen {
        account: agent,
        resource: crate::rooms::address_of(channel)?.resource,
    };
    match crate::place_names::ask(ctx, &asked)? {
        conversations_contract::Reply::Chosen { listening, notices } => Ok((listening, notices)),
        other => Err(unexpected_reply(
            conversations_contract::PROGRAM,
            "Chosen",
            &other,
        )),
    }
}
