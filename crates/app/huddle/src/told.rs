//! What huddle tells the notifications role: each ring, knock and letting in while it is asked,
//! one object for each call and asked account, withdrawn as the ask ends. An ask no one can be
//! told of is refused; its end stands whatever the role answers. The words of each are here too.
use ::program::{Error, ExecCtx, ProgramId, QueryCtx, Reply, unexpected_reply};
pub use huddle_contract::told::*;

use borsh::BorshSerialize;
use conversations_contract::{Hooks, Label, Tags};

use identity_contract::CallsAccount as _;
use notifications_contract::{
    Actor, Change, Noted, Object, Reason, Report, Source, Strength, Words, WordsAsk, for_the_seat,
};

use crate::state::{ASKS, CALLS};

use crate::{Asking, Query};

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
    refusal: Reply,
) -> Result<(), Error> {
    let Some(seat) = notifications_contract::seated(ctx.env()) else {
        return Ok(());
    };
    let object = Object::new(ASK, format!("{call}{ACCOUNT_AFTER}{account}"))?;
    let report = Report {
        revision: next_revision(ctx, &seat, &object)?,
        object,
        actor,
        relations,
        transfers: Vec::new(),
    };
    let ask = WordsAsk::of(
        |change| crate::Query::Words { change },
        &crate::Reply::Words(None),
    )?;
    let op = notifications_contract::Op::ReportWorded { report, ask };
    ctx.emit(&seat, &op, refusal);
    Ok(())
}

pub(crate) fn asked(ctx: &ExecCtx, call: &str, account: u64, asking: Asking) -> Result<(), Error> {
    let to = noted(asking, vec![account]);
    report(ctx, call, account, sender(ctx), to, Reply::None)
}

pub(crate) fn knock(
    ctx: &ExecCtx,
    call: &str,
    knocker: u64,
    joined: Vec<u64>,
) -> Result<(), Error> {
    let made = Actor::Account(knocker);
    let to = noted(Asking::Knock, joined);
    report(ctx, call, knocker, made, to, Reply::None)
}

pub(crate) fn still_knocks(ctx: &ExecCtx, call: &str, knocker: u64, joined: Vec<u64>) {
    let made = Actor::Account(knocker);
    let to = noted(Asking::Knock, joined);
    let _stands_told_or_not = report(ctx, call, knocker, made, to, Reply::Wanted);
}

pub(crate) fn ended(ctx: &ExecCtx, call: &str, account: u64) {
    let made = sender(ctx);
    let _ends_told_or_not = report(ctx, call, account, made, Vec::new(), Reply::Wanted);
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
    let register = conversations_contract::Op::Register { hooks: hooks() };
    ctx.emit(conversations_contract::PROGRAM, &register, Reply::None);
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

pub fn let_into(caller: &str) -> String {
    format!("You were let into {caller}'s call")
}

pub(crate) fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Words>, Error> {
    for_the_seat(ctx)?;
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
    let with = huddle_with(call.people().count());
    let called = match with.is_empty() {
        true => "Huddle".to_owned(),
        false => with.clone(),
    };
    let words = |title, body| Words::of(program, &opens, called, title, body);
    Ok(match reason.as_str() {
        RING => Some(Words {
            leave: ducklink::path(program, &["call", id, "leave"]),
            ..words(calling(&ctx.called(call.caller)?), with)
        }),
        KNOCK => Some(words(asking_to_join(&ctx.called(asked)?), String::new())),
        LET_IN => Some(words(let_into(&ctx.called(call.caller)?), String::new())),
        _ => None,
    })
}
