//! The owner notice an ask kept before its owner answered it as a choice, withdrawn once, and the
//! words an ask is told in.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, invalid};
use notifications_contract::{Actor, Object, Report};

use crate::AskRow;

const ASK: &str = "ask";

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

pub(crate) fn name_of(ctx: &QueryCtx, number: AccountNumber) -> Result<String, Error> {
    let asked = identity_contract::Query::Get { number };
    match ctx.query(identity_contract::PROGRAM, &asked)? {
        identity_contract::Reply::Account(Some(account)) => Ok(account.card.name),
        identity_contract::Reply::Account(None) => Ok(format!("account {number}")),
        _ => Err(invalid("identity answered Get with another reply")),
    }
}

pub(crate) fn title(asker: &str, row: &AskRow) -> String {
    format!("{asker} asks for {} on a device", row.name)
}
