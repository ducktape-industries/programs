//! What speech tells the notifications role: each ring while it rings, withdrawn as it is
//! answered, declined or runs out, the name speech answers conversations for one, and its words.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, Reply};
pub use speech_contract::told::*;

use borsh::BorshSerialize;
use conversations_contract::{Hooks, Label, Tags};

use identity_contract::CallsAccount as _;
use notifications_contract::{
    Actor, Change, Noted, Object, Reason, Report, Strength, Words, WordsAsk, for_the_seat,
};

use crate::Query;
use crate::rules::RINGS;

const RINGING: u64 = 1;
const ENDED: u64 = 2;

fn report(
    ctx: &ExecCtx,
    id: &str,
    revision: u64,
    actor: Actor,
    relations: Vec<Noted>,
) -> Result<(), Error> {
    let Some(seat) = notifications_contract::seated(ctx.env()) else {
        return Ok(());
    };
    let object = Object::new(RING, id)?;
    let report = Report {
        object,
        revision,
        actor,
        relations,
        transfers: Vec::new(),
    };
    let ask = WordsAsk::of(
        |change| crate::Query::Words { change },
        &crate::Reply::Words(None),
    )?;
    let op = notifications_contract::Op::ReportWorded { report, ask };
    ctx.emit(&seat, &op, Reply::None);
    Ok(())
}

pub(crate) fn rings(
    ctx: &ExecCtx,
    id: &str,
    by: AccountNumber,
    to: AccountNumber,
) -> Result<(), Error> {
    let rung = Noted {
        recipient: to,
        reason: Reason::Defined(RING.into()),
        detail: Vec::new(),
        strength: Some(Strength::Ring),
    };
    report(ctx, id, RINGING, Actor::Account(by), vec![rung])
}

pub(crate) fn ended(ctx: &ExecCtx, id: &str) -> Result<(), Error> {
    let own = Actor::Program(ctx.env().program.clone());
    report(ctx, id, ENDED, own, Vec::new())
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
    let names_a_ring = kind == RING;
    if !names_a_ring {
        return Ok(None);
    }
    let Some(ring) = RINGS.get(ctx, &id.to_owned())? else {
        return Ok(None);
    };
    if !ring.rings() {
        return Ok(None);
    }
    Ok(Some(Label {
        title: ring.reason,
        path: vec![ring.room, id.to_owned()],
    }))
}

pub fn calling(caller: &str) -> String {
    format!("{caller} is calling")
}

pub(crate) fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Words>, Error> {
    for_the_seat(ctx)?;
    let object = &change.source.object;
    if object.kind() != RING {
        return Ok(None);
    }
    let Some(ring) = RINGS.get(ctx, &object.id().to_owned())? else {
        return Ok(None);
    };
    Ok(Some(Words::of(
        &ctx.env().program,
        &[ring.room, object.id().to_owned()],
        ring.reason.clone(),
        calling(&ctx.called(ring.by)?),
        ring.reason,
    )))
}
