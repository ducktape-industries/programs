//! What speech tells the notifications role: each ring while it rings, withdrawn as it is
//! answered, declined or runs out, with its words. And what it answers conversations: a session's
//! own place, which the person and the agent of a call read and post at, and the names of both.
use ::program::{AccountNumber, Error, ExecCtx, Principal, QueryCtx, Reply};
pub use speech_contract::told::*;

use borsh::BorshSerialize;
use conversations_contract::{Access, Hearing, Hooks, Label, Level, Posting, Readers, Tags};

use identity_contract::CallsAccount as _;
use notifications_contract::{
    Actor, Change, Noted, Object, Reason, Report, Strength, Words, WordsAsk, for_the_seat,
};

use crate::rules::{RINGS, SESSIONS};
use crate::{Query, Ring, Session};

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
    let may_post = Query::MayPost {
        kind: kind.clone(),
        id: id.clone(),
        sender: Principal::Account(0),
    };
    let label = Query::Label { kind, id };
    Hooks {
        discussable: tags(&discussable, &crate::Reply::Discussable(None)),
        may_post: Some(tags(&may_post, &crate::Reply::MayPost(false))),
        told: None,
        link: None,
        hand: None,
        label: Some(tags(&label, &crate::Reply::Label(None))),
    }
}

pub(crate) fn discuss(ctx: &ExecCtx) {
    let register = conversations_contract::Op::Register { hooks: hooks() };
    ctx.emit(conversations_contract::PROGRAM, &register, Reply::None);
    let hearing = Query::Hearing {
        kind: String::new(),
        id: String::new(),
    };
    let register = conversations_contract::Op::RegisterHearing {
        hearing: tags(&hearing, &crate::Reply::Hearing(None)),
    };
    ctx.emit(conversations_contract::PROGRAM, &register, Reply::None);
}

fn session_of(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Session>, Error> {
    match kind == SESSION {
        true => SESSIONS.get(ctx, &id.to_owned()),
        false => Ok(None),
    }
}

fn peers(session: &Session) -> Vec<AccountNumber> {
    let mut peers = vec![session.by, session.with];
    peers.sort_unstable();
    peers.dedup();
    peers
}

pub(crate) fn discussable(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
    let session = session_of(ctx, kind, id)?;
    Ok(session.map(|session| Access {
        readers: Readers::Peers(peers(&session)),
        group: None,
        posting: Posting::Asked,
        hears_posts: false,
        moving: false,
    }))
}

pub(crate) fn may_post(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
    sender: &Principal,
) -> Result<bool, Error> {
    let (Some(session), Principal::Account(account)) = (session_of(ctx, kind, id)?, sender) else {
        return Ok(false);
    };
    Ok(peers(&session).contains(account))
}

pub(crate) fn hearing(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Hearing>, Error> {
    let session = session_of(ctx, kind, id)?;
    Ok(session.map(|session| Hearing {
        owner: Some(session.with),
        level: Level::All,
    }))
}

pub(crate) fn label(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Label>, Error> {
    match kind {
        RING => {
            let ring = RINGS.get(ctx, &id.to_owned())?.filter(Ring::rings);
            Ok(ring.map(|ring| Label {
                title: ring.reason,
                path: vec![ring.room, id.to_owned()],
            }))
        }
        SESSION => {
            let Some(session) = SESSIONS.get(ctx, &id.to_owned())? else {
                return Ok(None);
            };
            Ok(Some(Label {
                title: talked(ctx, &session)?,
                path: vec![session.room, id.to_owned()],
            }))
        }
        _ => Ok(None),
    }
}

pub(crate) fn talked(ctx: &QueryCtx, session: &Session) -> Result<String, Error> {
    let (person, agent) = (ctx.called(session.by)?, ctx.called(session.with)?);
    Ok(format!("Voice call between {person} and {agent}"))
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
