//! How harness's rows name the program of a place: by the name it had when the first was written,
//! chat by its contract's id, so a key written before a rename is the key read after one. An address
//! is spelled so as it comes in (`resource`, `address`, `message`) and by the program's name of now
//! as it goes out (`now_named`, `now_at`).
use ::program::{Error, ExecCtx, QueryCtx, unexpected_reply};
use messaging_trait::{Address, Message, PageRequest, Resource};
use store::{Item, Name, Renamed};

use crate::Place;

pub(crate) const NAMES: Renamed = Renamed::new("program-names/");
pub(crate) const TAKEN: Item<bool> = Item::new("program-names-taken");

pub(crate) fn program(ctx: &QueryCtx, program: &str) -> Result<String, Error> {
    NAMES.stored(ctx, program)
}

pub(crate) fn resource(ctx: &QueryCtx, mut resource: Resource) -> Result<Resource, Error> {
    resource.program = program(ctx, &resource.program)?;
    Ok(resource)
}

pub(crate) fn address(ctx: &QueryCtx, mut at: Address) -> Result<Address, Error> {
    at.resource = resource(ctx, at.resource)?;
    Ok(at)
}

pub(crate) fn message(ctx: &QueryCtx, mut message: Message) -> Result<Message, Error> {
    message.at = address(ctx, message.at)?;
    Ok(message)
}

pub(crate) fn now_named(ctx: &QueryCtx, resource: &Resource) -> Result<Resource, Error> {
    Ok(Resource {
        program: NAMES.now(ctx, &resource.program)?,
        ..resource.clone()
    })
}

pub(crate) fn now_at(ctx: &QueryCtx, at: &Address) -> Result<Address, Error> {
    Ok(Address {
        resource: now_named(ctx, &at.resource)?,
        ..at.clone()
    })
}

pub(crate) fn place(ctx: &QueryCtx, place: Place) -> Result<Place, Error> {
    Ok(Place::of(address(ctx, place.address())?, place.root()))
}

pub(crate) fn op(ctx: &QueryCtx, mut op: crate::Op) -> Result<crate::Op, Error> {
    match &mut op {
        crate::Op::OpenThread { place, .. }
        | crate::Op::OpenWork { place, .. }
        | crate::Op::Bind { place, .. }
        | crate::Op::BindFor { place, .. } => *place = self::place(ctx, place.clone())?,
        crate::Op::CloseBound { resource } | crate::Op::Tell { resource, .. } => {
            *resource = self::resource(ctx, resource.clone())?;
        }
        crate::Op::Answered { at, .. } => *at = address(ctx, at.clone())?,
        _ => {}
    }
    Ok(op)
}

pub(crate) fn place_key(ctx: &QueryCtx, key: &str) -> Result<String, Error> {
    match Place::of_key(key) {
        Some(named) => Ok(place(ctx, named)?.key()),
        None => Ok(key.to_owned()),
    }
}

pub(crate) fn root_key(ctx: &QueryCtx, key: &str) -> Result<String, Error> {
    match key.split_once(' ') {
        Some((named, rest)) => Ok(format!("{} {rest}", program(ctx, named)?)),
        None => Ok(key.to_owned()),
    }
}

/// A program's own name of now changes; its rows keep the one they have.
pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    NAMES.follow(ctx, from, to)
}

/// Takes the names conversations kept for harness before harness kept its own, once.
pub(crate) fn taken(ctx: &ExecCtx) -> Result<(), Error> {
    if TAKEN.get(ctx)?.unwrap_or(false) {
        return Ok(());
    }
    TAKEN.put(ctx, &true);
    let chat = chat_contract::PROGRAM;
    let chat_now = ctx.runs_as(chat)?;
    let mut chats_before = None;
    for (id, name) in kept_by_conversations(ctx)? {
        match &name {
            Name::StoredAs(before) if id == chat_now => chats_before = Some(before.clone()),
            Name::Now(now) if *now == chat_now => {}
            Name::StoredAs(_) | Name::Now(_) => NAMES.names().put(ctx, &id, &name),
        }
    }
    if chat_now != chat {
        NAMES.follow(ctx, chat, &chat_now)?;
    }
    if let Some(before) = chats_before.filter(|before| before != chat) {
        let as_named_now = Name::StoredAs(chat.to_owned());
        NAMES.names().put(ctx, &before, &as_named_now);
    }
    Ok(())
}

fn kept_by_conversations(ctx: &QueryCtx) -> Result<Vec<(String, Name)>, Error> {
    let program = conversations_contract::PROGRAM;
    if ctx.code_of(program)?.is_none() {
        return Ok(Vec::new());
    }
    let mut names = Vec::new();
    let mut page = PageRequest::every();
    loop {
        let asked = conversations_contract::Query::Renamed { page: page.clone() };
        let found = match ctx.query(program, &asked)? {
            conversations_contract::Reply::Renamed(found) => found,
            other => return Err(unexpected_reply(program, "Renamed", &other)),
        };
        names.extend(found.items);
        if found.next.is_none() {
            return Ok(names);
        }
        page.after = found.next;
    }
}

#[cfg(test)]
mod tests;
