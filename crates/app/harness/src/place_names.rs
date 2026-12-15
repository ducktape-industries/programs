//! A place crosses into harness named as conversations keeps it, by the name its program had when
//! its conversation was first written, so a key harness writes before a program's rename is the key
//! it reads after one. Every reply harness reads from conversations comes through `ask` or `reply`,
//! and every op through `op`, once, before both its access check and its execution read it.
use ::program::{Error, QueryCtx, unexpected_reply};
use conversations::{Address, MsgRow, Query, Reply, Resource};
use store::PageResponse;

use crate::Place;

pub(crate) fn program(ctx: &QueryCtx, program: &str) -> Result<String, Error> {
    let asked = Query::KeptAs {
        program: program.to_owned(),
    };
    match ctx.query(conversations::PROGRAM, &asked)? {
        Reply::KeptAs(kept) => Ok(kept),
        other => Err(unexpected_reply(conversations::PROGRAM, "KeptAs", &other)),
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

pub(crate) fn place(ctx: &QueryCtx, place: Place) -> Result<Place, Error> {
    Ok(Place::of(address(ctx, place.address())?, place.root()))
}

pub(crate) fn op(ctx: &QueryCtx, mut op: crate::Op) -> Result<crate::Op, Error> {
    match &mut op {
        crate::Op::OpenThread { place, .. }
        | crate::Op::OpenWork { place, .. }
        | crate::Op::Bind { place, .. }
        | crate::Op::BindFor { place, .. } => *place = self::place(ctx, place.clone())?,
        crate::Op::Covers {
            resource, place, ..
        } => {
            *resource = self::resource(ctx, resource.clone())?;
            *place = self::place(ctx, place.clone())?;
        }
        crate::Op::CloseBound { resource } => *resource = self::resource(ctx, resource.clone())?,
        crate::Op::Answered { at, .. } => *at = address(ctx, at.clone())?,
        crate::Op::Wait {
            event: crate::WaitFor::Message { channel, .. },
            ..
        } => *channel = room(ctx, channel)?,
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

pub(crate) fn room(ctx: &QueryCtx, room: &str) -> Result<String, Error> {
    let at = address(ctx, crate::rooms::address_of(room)?)?;
    Ok(crate::rooms::of(&at))
}

pub(crate) fn root_key(ctx: &QueryCtx, key: &str) -> Result<String, Error> {
    match key.split_once(' ') {
        Some((named, rest)) => Ok(format!("{} {rest}", program(ctx, named)?)),
        None => Ok(key.to_owned()),
    }
}

pub(crate) fn row(ctx: &QueryCtx, mut row: MsgRow) -> Result<MsgRow, Error> {
    row.root_key = root_key(ctx, &row.root_key)?;
    Ok(row)
}

pub(crate) fn ask(ctx: &QueryCtx, asked: &Query) -> Result<Reply, Error> {
    reply(ctx, ctx.query(conversations::PROGRAM, asked)?)
}

pub(crate) fn reply(ctx: &QueryCtx, reply: Reply) -> Result<Reply, Error> {
    let one = |found: Option<MsgRow>| found.map(|found| row(ctx, found)).transpose();
    let rows = |found: Vec<MsgRow>| -> Result<Vec<MsgRow>, Error> {
        found.into_iter().map(|found| row(ctx, found)).collect()
    };
    Ok(match reply {
        Reply::Message(found) => Reply::Message(one(found)?),
        Reply::Attention(found) => Reply::Attention(one(found)?),
        Reply::Messages(found) => Reply::Messages(rows(found)?),
        Reply::Roots(page) => Reply::Roots(PageResponse {
            items: rows(page.items)?,
            ..page
        }),
        Reply::Thread { root, replies } => Reply::Thread {
            root: one(root)?,
            replies: PageResponse {
                items: rows(replies.items)?,
                ..replies
            },
        },
        Reply::Quoted(page) => {
            let mut items = Vec::new();
            for ((at, seq), found) in page.items {
                items.push(((resource(ctx, at)?, seq), one(found)?));
            }
            Reply::Quoted(PageResponse { items, ..page })
        }
        Reply::Place(at) => Reply::Place(at.map(|at| address(ctx, at)).transpose()?),
        Reply::Linked(Some((at, seq))) => Reply::Linked(Some((resource(ctx, at)?, seq))),
        Reply::Owed(Some(mut owed)) => {
            owed.at = address(ctx, owed.at)?;
            Reply::Owed(Some(owed))
        }
        Reply::LastResponders(page) => {
            let mut items = Vec::new();
            for mut last in page.items {
                last.at = address(ctx, last.at)?;
                items.push(last);
            }
            Reply::LastResponders(PageResponse { items, ..page })
        }
        other => other,
    })
}

#[cfg(test)]
mod tests;
