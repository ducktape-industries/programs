//! What huddle tells the notifications role: each ring, knock and letting in while it is asked,
//! one object for each call and asked account, withdrawn as the ask ends, and the name huddle
//! answers conversations for one.
use ::program::{Error, ExecCtx, ProgramId, QueryCtx, Reply, unexpected_reply};
use borsh::BorshSerialize;
use conversations::{Hooks, Label, Tags};
use notifications_contract::{Actor, Noted, Object, Reason, Report, Source, Strength};

use crate::state::{ASKS, CALLS};
use crate::{Asking, Query};

pub const ASK: &str = "ask";
pub const RING: &str = "ring";
pub const KNOCK: &str = "knock";
pub const LET_IN: &str = "in";

fn sender(ctx: &ExecCtx) -> Actor {
    match ctx.sender_account() {
        Ok(account) => Actor::Account(account),
        Err(_) => Actor::Program(ctx.env().program.clone()),
    }
}

fn noted(asking: Asking, to: Vec<u64>) -> Vec<Noted> {
    let (reason, strength) = match asking {
        Asking::Ring => (RING, Strength::Ring),
        Asking::Knock => (KNOCK, Strength::Alert),
        Asking::LetIn => (LET_IN, Strength::Alert),
    };
    to.into_iter()
        .map(|recipient| Noted {
            recipient,
            reason: Reason::Defined(reason.into()),
            detail: Vec::new(),
            strength: Some(strength),
        })
        .collect()
}

fn next_revision(ctx: &ExecCtx, seat: &ProgramId, object: &Object) -> Result<u64, Error> {
    let source = Source {
        program: ctx.env().program.clone(),
        object: object.clone(),
    };
    let asked = notifications_contract::Query::Relations { source };
    let held = match ctx.query(seat, &asked)? {
        notifications_contract::Reply::Relations(held) => held,
        other => return Err(unexpected_reply(seat, "Relations", &other)),
    };
    Ok(held.map_or(0, |held| held.revision) + 1)
}

fn report(
    ctx: &ExecCtx,
    call: &str,
    account: u64,
    actor: Actor,
    relations: Vec<Noted>,
) -> Result<(), Error> {
    let Some(seat) = notifications_contract::seated(ctx.env()) else {
        return Ok(());
    };
    let object = Object {
        kind: ASK.into(),
        id: format!("{call}/{account}"),
    };
    let report = Report {
        revision: next_revision(ctx, &seat, &object)?,
        object,
        actor,
        relations,
        transfers: Vec::new(),
    };
    let op = notifications_contract::Op::Report(report);
    ctx.emit(&seat, &op, Reply::None);
    Ok(())
}

pub(crate) fn asked(ctx: &ExecCtx, call: &str, account: u64, asking: Asking) -> Result<(), Error> {
    let to = noted(asking, vec![account]);
    report(ctx, call, account, sender(ctx), to)
}

pub(crate) fn knock(
    ctx: &ExecCtx,
    call: &str,
    knocker: u64,
    joined: Vec<u64>,
) -> Result<(), Error> {
    let made = Actor::Account(knocker);
    report(ctx, call, knocker, made, noted(Asking::Knock, joined))
}

pub(crate) fn ended(ctx: &ExecCtx, call: &str, account: u64) -> Result<(), Error> {
    report(ctx, call, account, sender(ctx), Vec::new())
}

fn tag(value: &impl BorshSerialize) -> u8 {
    abi::encode(value)[0]
}

fn tags(query: &Query, reply: &crate::Reply) -> Tags {
    Tags {
        query: tag(query),
        reply: tag(reply),
    }
}

pub(crate) fn hooks() -> Hooks {
    let (kind, id) = (String::new(), String::new());
    let discussable = Query::Discussable {
        kind: kind.clone(),
        id: id.clone(),
    };
    let label = Query::Label { kind, id };
    Hooks {
        discussable: tags(&discussable, &crate::Reply::Discussable(None)),
        may_post: None,
        told: None,
        link: None,
        hand: None,
        label: Some(tags(&label, &crate::Reply::Label(None))),
    }
}

pub(crate) fn discuss(ctx: &ExecCtx) {
    let register = conversations::Op::Register { hooks: hooks() };
    ctx.emit(conversations::PROGRAM, &register, Reply::None);
}

pub(crate) fn label(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Label>, Error> {
    let names_an_ask = kind == ASK;
    if !names_an_ask {
        return Ok(None);
    }
    let Some((call, account)) = id.rsplit_once('/') else {
        return Ok(None);
    };
    let Ok(account) = account.parse::<u64>() else {
        return Ok(None);
    };
    let Some(ask) = ASKS.get(ctx, &(call.to_owned(), account))? else {
        return Ok(None);
    };
    let title = match ask.asking {
        Asking::Ring => {
            let Some(held) = CALLS.get(ctx, &call.to_owned())? else {
                return Ok(None);
            };
            format!("Huddle with {} people", held.people().count())
        }
        Asking::Knock => "Asking to join your Huddle".to_owned(),
        Asking::LetIn => "You were let into the Huddle".to_owned(),
    };
    Ok(Some(Label {
        title,
        path: vec!["call".to_owned(), call.to_owned()],
    }))
}
