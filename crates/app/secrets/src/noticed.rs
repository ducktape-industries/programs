//! What secrets tells attribution and conversations about each ask: its owner while it waits for
//! them, withdrawn once it does not, and the label its notice reads.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, invalid};
use attribution::{Actor, Object, Reason, Relation, Update};
use borsh::BorshSerialize;
use conversations::{Hooks, Label, Tags};

use crate::asks::ask_row;
use crate::{AskRow, AskState, For, Query, Reply};

pub const ASK: &str = "ask";
pub const ASKED: &str = "Waiting for you";

fn waiting(row: &AskRow) -> bool {
    matches!(row.state, AskState::WaitingOwner | AskState::WaitingValue)
}

pub fn relations(row: &AskRow) -> Vec<Relation> {
    let owner = Relation {
        recipient: row.owner,
        reason: Reason::Defined(ASKED.into()),
        detail: Vec::new(),
    };
    waiting(row).then_some(owner).into_iter().collect()
}

fn actor(ctx: &ExecCtx) -> Result<Actor, Error> {
    match ctx.sender_account() {
        Ok(account) => Ok(Actor::Account(account)),
        Err(_) => Ok(Actor::Key(ctx.env().signer()?)),
    }
}

fn send(ctx: &ExecCtx, id: u64, revision: u64, relations: Vec<Relation>) -> Result<(), Error> {
    let update = Update {
        object: Object {
            kind: ASK.into(),
            id: id.to_string(),
        },
        revision,
        actor: actor(ctx)?,
        relations,
        transfers: Vec::new(),
    };
    let op = attribution::Op::Attribute(update);
    ctx.emit(attribution::PROGRAM, &op, ::program::Reply::None);
    Ok(())
}

pub(crate) fn report(ctx: &ExecCtx, id: u64, row: &AskRow) -> Result<(), Error> {
    send(ctx, id, row.revision, relations(row))
}

pub(crate) fn withdraw(ctx: &ExecCtx, id: u64, row: &AskRow) -> Result<(), Error> {
    send(ctx, id, row.revision + 1, Vec::new())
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

pub(crate) fn register(ctx: &ExecCtx) {
    let op = conversations::Op::Register { hooks: hooks() };
    ctx.emit(conversations::PROGRAM, &op, ::program::Reply::None);
}

fn name_of(ctx: &QueryCtx, number: AccountNumber) -> Result<String, Error> {
    let asked = identity_contract::Query::Get { number };
    match ctx.query(identity_contract::PROGRAM, &asked)? {
        identity_contract::Reply::Account(Some(account)) => Ok(account.card.name),
        identity_contract::Reply::Account(None) => Ok(format!("account {number}")),
        _ => Err(invalid("identity answered Get with another reply")),
    }
}

pub fn asker(row: &AskRow) -> Option<AccountNumber> {
    match &row.why {
        For::Inject { account, .. } => Some(*account),
        For::Deliver => row.by,
    }
}

pub fn title(asker: &str, row: &AskRow) -> String {
    match &row.why {
        For::Inject { dest, .. } => format!("{asker} asks to use {} at {dest}", row.name),
        For::Deliver => format!("{asker} asks for {} on a device", row.name),
    }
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
