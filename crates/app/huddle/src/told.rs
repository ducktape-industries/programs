//! What huddle tells the notifications role: each ring, knock and letting in while it is asked,
//! one object for each call and asked account, withdrawn as the ask ends. An ask no one can be
//! told of is refused; its end stands whatever the role answers. The words of each are here too.
use ::program::{Error, ExecCtx, QueryCtx};
pub use huddle_contract::told::*;

use resource_trait::Label;

use identity_role::CallsAccount as _;
use notifications_trait::{Noted, Report, Strength};
use notifier_trait::{Actor, Change, Object, Reason, Words};

use crate::state::{ASKS, CALLS, HELD};

use crate::{Asking, places};

const ACCOUNT_AFTER: char = ':';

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

fn told(call: &str, account: u64, actor: Actor, relations: Vec<Noted>) -> Result<Report, Error> {
    Ok(Report {
        object: Object::new(ASK, format!("{call}{ACCOUNT_AFTER}{account}"))?,
        actor,
        relations,
    })
}

pub(crate) fn asked(ctx: &ExecCtx, call: &str, account: u64, asking: Asking) -> Result<(), Error> {
    let to = noted(asking, vec![account]);
    notifications_trait::report(ctx, vec![told(call, account, sender(ctx), to)?]);
    Ok(())
}

pub(crate) fn knock(
    ctx: &ExecCtx,
    call: &str,
    knocker: u64,
    joined: Vec<u64>,
) -> Result<(), Error> {
    let made = Actor::Account(knocker);
    let to = noted(Asking::Knock, joined);
    notifications_trait::report(ctx, vec![told(call, knocker, made, to)?]);
    Ok(())
}

pub(crate) fn still_knocks(ctx: &ExecCtx, call: &str, knocker: u64, joined: Vec<u64>) {
    let made = Actor::Account(knocker);
    let to = noted(Asking::Knock, joined);
    if let Ok(told) = told(call, knocker, made, to) {
        notifications_trait::try_report(ctx, vec![told]);
    }
}

pub(crate) fn ended(ctx: &ExecCtx, call: &str, account: u64) {
    let made = sender(ctx);
    if let Ok(told) = told(call, account, made, Vec::new()) {
        notifications_trait::try_report(ctx, vec![told]);
    }
}

pub(crate) fn label(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Label>, Error> {
    let names_an_ask = kind == ASK;
    if !names_an_ask {
        return Ok(None);
    }
    let Some((call, account)) = id.rsplit_once(ACCOUNT_AFTER) else {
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
            let places = crate::rules::places(ctx, call, &held)?;
            format!("Huddle with {} people", places.len())
        }
        Asking::Knock => "Asking to join your Huddle".to_owned(),
        Asking::LetIn => "You were let into the Huddle".to_owned(),
    };
    Ok(Some(Label {
        title,
        path: vec!["call".to_owned(), call.to_owned()],
    }))
}

/// What the thing a call is held at is called, for one who reads it. A room goes unnamed: in the one two
/// people have to themselves its name only says the caller's again.
fn held_on(ctx: &QueryCtx, call: &str, reader: u64) -> Result<Option<String>, Error> {
    let Some(at) = HELD.get(ctx, &call.to_owned())? else {
        return Ok(None);
    };
    let at = places::settled(ctx, at)?;
    if places::place(ctx, &at).is_some() {
        return Ok(None);
    }
    let access = places::access(ctx, &at.resource);
    let reads = access.is_some_and(|access| access.readers.admit(reader));
    if !reads {
        return Ok(None);
    }
    Ok(places::label(ctx, &at.resource).map(|label| label.title))
}

pub fn let_into(caller: &str) -> String {
    format!("You were let into {caller}'s call")
}

pub(crate) fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Words>, Error> {
    let object = &change.source.object;
    let named = object.id().rsplit_once(ACCOUNT_AFTER);
    let Some((id, asked)) = named.filter(|_| object.kind() == ASK) else {
        return Ok(None);
    };
    let (Ok(asked), Some(call)) = (asked.parse::<u64>(), CALLS.get(ctx, &id.to_owned())?) else {
        return Ok(None);
    };
    let Reason::Defined(reason) = &change.reason else {
        return Ok(None);
    };
    let program = &ctx.env().program;
    let opens = ["call".to_owned(), id.to_owned()];
    let people = call.people().count();
    let with = huddle_with(people);
    let called = match with.is_empty() {
        true => "Huddle".to_owned(),
        false => with,
    };
    let words = |title, body| Words::of(program, &opens, called, title, body);
    Ok(match reason.as_str() {
        RING => {
            let on = held_on(ctx, id, change.recipient)?;
            let caller = ctx.called(call.caller)?;
            Some(Words {
                leave: ducklink::path(program, &["call", id, "leave"]),
                ..words(calling(&caller), rung_about(on.as_deref(), people))
            })
        }
        KNOCK => Some(words(asking_to_join(&ctx.called(asked)?), String::new())),
        LET_IN => Some(words(let_into(&ctx.called(call.caller)?), String::new())),
        _ => None,
    })
}
