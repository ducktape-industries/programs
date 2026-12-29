//! What the chat tools ask chat and conversations for an agent, by the `As` both take from harness,
//! and how a row of theirs names its place in harness.
use ::program::{AccountNumber, Error, Principal, QueryCtx};
use conversations_contract::{MsgRow, PROGRAM, Query, Reply};
use messaging_trait::Address;
use store::PageResponse;

use crate::place_names::{address, resource, root_key};

pub(crate) fn place(row: &MsgRow) -> Result<Address, Error> {
    Address::of_root_key(&row.root_key).ok_or_else(|| {
        ::program::invalid(format!(
            "message {} sits at no conversations place",
            row.message_id
        ))
    })
}

pub(crate) fn room(row: &MsgRow) -> String {
    chat_contract::room_of(&row.root_key).unwrap_or_else(|| format!("/{}", row.root_key))
}

pub(crate) fn chat_for(
    ctx: &QueryCtx,
    agent: AccountNumber,
    query: &chat_contract::Query,
) -> Result<chat_contract::Reply, Error> {
    let asked = chat_contract::Query::As {
        reader: chat_contract::Principal::Account(agent),
        query: abi::encode(query),
    };
    crate::readers::read(ctx, agent, chat_contract::PROGRAM, |ctx| {
        ctx.query(chat_contract::PROGRAM, &asked)
    })
}

pub(crate) fn said_for(
    ctx: &QueryCtx,
    agent: AccountNumber,
    query: &Query,
) -> Result<Reply, Error> {
    let asked = Query::As {
        reader: Principal::Account(agent),
        query: abi::encode(query),
    };
    let reply = crate::readers::read(ctx, agent, PROGRAM, |ctx| ctx.query(PROGRAM, &asked))?;
    spelled(ctx, reply)
}

fn row(ctx: &QueryCtx, mut row: MsgRow) -> Result<MsgRow, Error> {
    row.root_key = root_key(ctx, &row.root_key)?;
    Ok(row)
}

fn spelled(ctx: &QueryCtx, reply: Reply) -> Result<Reply, Error> {
    let one = |found: Option<MsgRow>| found.map(|found| row(ctx, found)).transpose();
    let rows = |found: Vec<MsgRow>| -> Result<Vec<MsgRow>, Error> {
        found.into_iter().map(|found| row(ctx, found)).collect()
    };
    Ok(match reply {
        Reply::Message(found) => Reply::Message(one(found)?),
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
        Reply::LinkedAt(Some((at, seq))) => Reply::LinkedAt(Some((address(ctx, at)?, seq))),
        other => other,
    })
}
