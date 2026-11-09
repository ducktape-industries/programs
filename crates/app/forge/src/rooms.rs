//! One-time: `HandRooms` hands forge-chat each chat room forge's own account still owns, the
//! change rooms forge opened before forge-chat kept them, one page a block until the last.
//! Goes once duckpond has run it.
use ::program::{Error, ExecCtx, Principal, ProgramId, QueryCtx, Reply, invalid, unexpected_reply};
use ownership::{
    Linked, PageRequest, PageResponse, Party, PolicyId, Query, again_next_block, by_itself,
};

use crate::PROGRAM;
use crate::contract::Op;

const ROOM: &str = "chat.channel";
const FORGE_CHAT: &str = "ducktape-industries/forge-chat";

pub(crate) fn hand_rooms(ctx: &ExecCtx, after: Option<Vec<u8>>, limit: u64) -> Result<(), Error> {
    if !by_itself(ctx)? {
        ctx.emit(PROGRAM, &Op::HandRooms { after, limit }, Reply::None);
        return Ok(());
    }
    let Some(Principal::Account(own)) = ctx.env().sender.clone() else {
        return Err(invalid(
            "forge hands its rooms as its own account".to_owned(),
        ));
    };
    let owner = Party::Account(own);
    let guardian = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let Some(policy) = only_me(ctx, &guardian, &owner)? else {
        return Ok(());
    };
    let page = linked(ctx, &guardian, policy, after, limit)?;
    for item in page.items {
        if !own_room(ctx, &guardian, &item, &owner)? {
            continue;
        }
        let transfer = ownership::Op::Transfer {
            program: item.program,
            key: item.key,
            to: Party::Program(FORGE_CHAT.into()),
        };
        ctx.emit(guardian.clone(), &transfer, Reply::None);
    }
    match page.next {
        Some(after) => again_next_block(
            ctx,
            &Op::HandRooms {
                after: Some(after),
                limit,
            },
        ),
        None => Ok(()),
    }
}

fn only_me(ctx: &QueryCtx, guardian: &ProgramId, owner: &Party) -> Result<Option<PolicyId>, Error> {
    let asked = Query::OnlyMe {
        owner: owner.clone(),
    };
    match ctx.query::<Query, ownership::Reply>(guardian, &asked)? {
        ownership::Reply::OnlyMe(policy) => Ok(policy),
        other => Err(unexpected_reply(guardian, "OnlyMe", &other)),
    }
}

fn linked(
    ctx: &QueryCtx,
    guardian: &ProgramId,
    policy: PolicyId,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<PageResponse<Linked>, Error> {
    let asked = Query::Linked {
        policy,
        page: PageRequest {
            after,
            limit: Some(limit),
        },
    };
    match ctx.query::<Query, ownership::Reply>(guardian, &asked)? {
        ownership::Reply::Linked(page) => Ok(page),
        other => Err(unexpected_reply(guardian, "Linked", &other)),
    }
}

fn own_room(
    ctx: &QueryCtx,
    guardian: &ProgramId,
    item: &Linked,
    owner: &Party,
) -> Result<bool, Error> {
    let asked = Query::Record {
        program: item.program.clone(),
        key: item.key.clone(),
    };
    match ctx.query::<Query, ownership::Reply>(guardian, &asked)? {
        ownership::Reply::Record(record) => Ok(record
            .is_some_and(|record| record.owner == *owner && record.kind.as_deref() == Some(ROOM))),
        other => Err(unexpected_reply(guardian, "Record", &other)),
    }
}
