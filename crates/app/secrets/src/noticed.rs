//! What secrets tells the notifications role and conversations about each ask: the owner notice an
//! ask kept before its owner answered it as a choice, withdrawn once, and the label it reads.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, invalid};
use borsh::BorshSerialize;
use conversations_contract::{Hooks, Label, Tags};
use notifications_contract::{Actor, Object, Report};

use crate::asks::ask_row;
use crate::{AskRow, Query, Reply};

pub const ASK: &str = "ask";

fn actor(ctx: &ExecCtx) -> Result<Actor, Error> {
    match ctx.sender_account() {
        Ok(account) => Ok(Actor::Account(account)),
        Err(_) => Ok(Actor::Key(ctx.env().signer()?)),
    }
}

pub(crate) fn clear(ctx: &ExecCtx, id: u64, revision: u64) -> Result<(), Error> {
    let Some(seat) = notifications_contract::seated(ctx.env()) else {
        return Ok(());
    };
    let report = Report {
        object: Object::new(ASK, id.to_string())?,
        revision,
        actor: actor(ctx)?,
        relations: Vec::new(),
        transfers: Vec::new(),
    };
    let op = notifications_contract::Op::Report(report);
    ctx.emit(&seat, &op, ::program::Reply::None);
    Ok(())
}

fn tag(value: &impl BorshSerialize) -> u8 {
    abi::encode(value)[0]
}

fn tags(query: &Query, reply: &Reply) -> Tags {
    Tags {
        query: tag(query),
        reply: tag(reply),
    }
}

pub fn hooks() -> Hooks {
    let (kind, id) = (String::new(), String::new());
    Hooks {
        discussable: tags(
            &Query::Discussable {
                kind: kind.clone(),
                id: id.clone(),
            },
            &Reply::Discussable(None),
        ),
        may_post: None,
        told: None,
        link: None,
        hand: None,
        label: Some(tags(&Query::Label { kind, id }, &Reply::Label(None))),
    }
}

pub(crate) fn register(ctx: &ExecCtx) -> Result<(), Error> {
    let op = conversations_contract::Op::Register { hooks: hooks() };
    ctx.emit(conversations_contract::PROGRAM, &op, ::program::Reply::None);
    halo_contract::open_lane(ctx, crate::lane::LANE, halo_contract::Class::Client)
}

pub(crate) fn name_of(ctx: &QueryCtx, number: AccountNumber) -> Result<String, Error> {
    let asked = identity_contract::Query::Get { number };
    match ctx.query(identity_contract::PROGRAM, &asked)? {
        identity_contract::Reply::Account(Some(account)) => Ok(account.card.name),
        identity_contract::Reply::Account(None) => Ok(format!("account {number}")),
        _ => Err(invalid("identity answered Get with another reply")),
    }
}

pub fn asker(row: &AskRow) -> Option<AccountNumber> {
    row.by
}

pub fn title(asker: &str, row: &AskRow) -> String {
    format!("{asker} asks for {} on a device", row.name)
}

pub(crate) fn label(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Label>, Error> {
    if kind != ASK {
        return Ok(None);
    }
    let Ok(id) = id.parse::<u64>() else {
        return Ok(None);
    };
    let Some(row) = ask_row(ctx, id)? else {
        return Ok(None);
    };
    let Some(account) = asker(&row) else {
        return Ok(None);
    };
    Ok(Some(Label {
        title: title(&name_of(ctx, account)?, &row),
        path: vec![ASK.into(), id.to_string()],
    }))
}
