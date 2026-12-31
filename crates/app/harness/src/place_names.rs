//! How harness's rows name the program of a place: by the name it had when the first was written, and
//! the one that fills the role `rooms` by one name whoever it is (`rooms::ROWS`), so a key written
//! before a rename, or before that role passed on, is the key read after it. An address is spelled so
//! once, as it comes in (`resource`, `address`, `message`), and goes out by the name its program has
//! now (`now_named`, `now_at`): spelled twice, a room of whoever fills the role is another's.
use std::collections::BTreeMap;

use ::program::within::filled_by;
use ::program::{Error, ExecCtx, ProgramId, QueryCtx, code};
use harness_contract::rooms::{self, ROWS};
use messaging_trait::{Address, Message, Resource};
use programs_role::ask;
use store::{Item, Name, Renamed};

use crate::Place;

pub(crate) const NAMES: Renamed = Renamed::new("program-names/");
pub(crate) const TAKEN: Item<bool> = Item::new("program-names-taken");

pub(crate) fn program(ctx: &QueryCtx, program: &str) -> Result<String, Error> {
    let keeps_rooms = filled_by::<rooms_trait::Op>(ctx);
    if keeps_rooms.is_some() && keeps_rooms == Some(NAMES.now(ctx, program)?) {
        return Ok(ROWS.to_owned());
    }
    let stored = NAMES.stored(ctx, program)?;
    Ok(rooms::program_in_rows(&stored, keeps_rooms.as_deref()).to_owned())
}

/// The program that keeps the rooms: the one the rows name `ROWS`.
pub(crate) fn keeps_rooms(ctx: &QueryCtx) -> Result<ProgramId, Error> {
    program_now(ctx, ROWS)
}

/// The name a program the rows name runs under now.
pub(crate) fn program_now(ctx: &QueryCtx, in_rows: &str) -> Result<ProgramId, Error> {
    match filled_by::<rooms_trait::Op>(ctx) {
        Some(keeps_rooms) if in_rows == ROWS => Ok(keeps_rooms),
        Some(_) | None => NAMES.now(ctx, rooms::program_now(in_rows, None)),
    }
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
        program: program_now(ctx, &resource.program)?,
        ..resource.clone()
    })
}

pub(crate) fn now_at(ctx: &QueryCtx, at: &Address) -> Result<Address, Error> {
    Ok(Address {
        resource: now_named(ctx, &at.resource)?,
        ..at.clone()
    })
}

/// The place an address a tool was given names.
pub(crate) fn place_named(ctx: &QueryCtx, at: Address) -> Result<Place, Error> {
    let at = address(ctx, at)?;
    let thread = at.thread();
    Ok(Place::of(at, thread))
}

/// A room's place names no program, so it is spelled as the rows are already.
pub(crate) fn place(ctx: &QueryCtx, place: Place) -> Result<Place, Error> {
    match place.is_a_room() {
        true => Ok(place),
        false => Ok(Place::of(address(ctx, place.address())?, place.root())),
    }
}

pub(crate) fn op(ctx: &QueryCtx, mut op: crate::Op) -> Result<crate::Op, Error> {
    match &mut op {
        crate::Op::OpenThread { place, .. }
        | crate::Op::OpenWork { place, .. }
        | crate::Op::Bind { place, .. }
        | crate::Op::BindFor { place, .. } => *place = self::place(ctx, place.clone())?,
        crate::Op::CloseBound { resource }
        | crate::Op::Tell { resource, .. }
        | crate::Op::ClearNotes { resource } => {
            *resource = self::resource(ctx, resource.clone())?;
        }
        crate::Op::Answered { at, .. } | crate::Op::SpeakFor { at, .. } => {
            *at = address(ctx, at.clone())?
        }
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

/// A room as a settings file names it, as the rows key it: a room by its id, any other place by a key
/// whose program goes by the name it has now.
pub(crate) fn room_named(ctx: &QueryCtx, entry: &str) -> Result<String, Error> {
    if !entry.starts_with('/') {
        return Ok(entry.to_owned());
    }
    Ok(rooms::of(&address(ctx, rooms::address_of(entry)?)?))
}

/// A root key of harness's own rows, kept under a name its program had since.
pub(crate) fn root_key(ctx: &QueryCtx, key: &str) -> Result<String, Error> {
    match key.split_once(' ') {
        Some((named, rest)) => Ok(format!("{} {rest}", NAMES.stored(ctx, named)?)),
        None => Ok(key.to_owned()),
    }
}

/// A program's own name of now changes; its rows keep the one they have.
pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    NAMES.follow(ctx, from, to)
}

/// Takes the renames that landed before harness kept names of its own, once: rows name a program by the
/// first it had, and what kept the rooms then by `ROWS`.
pub(crate) fn taken(ctx: &ExecCtx) -> Result<(), Error> {
    if TAKEN.get(ctx)?.unwrap_or(false) {
        return Ok(());
    }
    TAKEN.put(ctx, &true);
    let kept_rooms = ctx.runs_as(ROWS)?;
    for (now, before) in names_before(ctx)? {
        if now != kept_rooms {
            let later = before.iter().skip(1).chain([&now]);
            for (from, to) in before.iter().zip(later) {
                NAMES.follow(ctx, from, to)?;
            }
            continue;
        }
        let others = before.iter().chain([&now]).filter(|name| *name != ROWS);
        for name in others {
            let named = Name::StoredAs(ROWS.to_owned());
            NAMES.names().put(ctx, name, &named);
        }
        if now != ROWS {
            NAMES.names().put(ctx, &ROWS.to_owned(), &Name::Now(now));
        }
    }
    Ok(())
}

/// The names each renamed program had before the one it has now, oldest first: none on a network that
/// renames no program.
fn names_before(ctx: &QueryCtx) -> Result<BTreeMap<ProgramId, Vec<ProgramId>>, Error> {
    let renames = match ctx.ask_role(ask::Renames(ctx.env().height)) {
        Err(refused) if refused.code == code::UNSUPPORTED => Vec::new(),
        renames => renames?,
    };
    let mut names: BTreeMap<ProgramId, Vec<ProgramId>> = BTreeMap::new();
    for (before, now) in renames {
        names.entry(now).or_default().push(before);
    }
    Ok(names)
}

#[cfg(test)]
pub(crate) mod tests;
