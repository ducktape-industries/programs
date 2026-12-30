//! What speech tells the notifications role: each ring while it rings, withdrawn as it is
//! answered, declined or runs out, with its words. And what it answers whoever keeps the
//! conversations: a session's own place, which the person and the agent of a call read and post at,
//! and the names of both.
use ::program::{AccountNumber, Error, ExecCtx, Principal, QueryCtx};
pub use speech_contract::told::*;

use resource_trait::{
    Access, Address, Described, Hearing, Label, Level, Posting, Readers, Resources, To, What,
};

use identity_role::CallsAccount as _;
use notifications_trait::{Noted, Report, Strength};
use notifier_trait::{Actor, Change, Object, Reason, Words};

use crate::program::Speech;
use crate::rules::{RINGS, SESSIONS};
use crate::{Ring, Session};

fn report(ctx: &ExecCtx, id: &str, actor: Actor, relations: Vec<Noted>) -> Result<(), Error> {
    let object = Object::new(RING, id)?;
    let report = Report {
        object,
        actor,
        relations,
    };
    notifications_trait::report(ctx, vec![report]);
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
    report(ctx, id, Actor::Account(by), vec![rung])
}

pub(crate) fn ended(ctx: &ExecCtx, id: &str) -> Result<(), Error> {
    let own = Actor::Program(ctx.env().program.clone());
    report(ctx, id, own, Vec::new())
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

pub(crate) fn access(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
    let session = session_of(ctx, kind, id)?;
    Ok(session.map(|session| Access {
        readers: Readers::Peers(peers(&session)),
        posting: Posting::Asked,
        hearing: Some(Hearing {
            owner: Some(session.with),
            level: Level::All,
        }),
        ..Access::OPEN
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

impl Resources for Speech {
    fn access(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
        access(ctx, kind, id)
    }

    fn admits(
        ctx: &QueryCtx,
        kind: &str,
        id: &str,
        to: To,
        who: Vec<Principal>,
    ) -> Result<Vec<Principal>, Error> {
        let mut admitted = Vec::new();
        for one in who {
            let is_let = match to {
                To::Post => may_post(ctx, kind, id, &one)?,
                To::TakePart | To::Answer => true,
                To::BeNamed => resource_trait::is_of_this_network(&one),
            };
            if is_let {
                admitted.push(one);
            }
        }
        Ok(admitted)
    }

    fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, Error> {
        let (kind, id, room) = match what {
            What::Object { kind, id, part } if part.is_empty() => (kind, id, None),
            What::Object { .. } | What::Item { .. } => return Ok(None),
            What::Link { tail } => match tail.as_slice() {
                [room, id] => {
                    let kind = match RINGS.get(ctx, id)? {
                        Some(_) => RING,
                        None => SESSION,
                    };
                    (kind.to_owned(), id.clone(), Some(room.clone()))
                }
                _ => return Ok(None),
            },
        };
        let label = label(ctx, &kind, &id)?;
        let label = label.filter(|label| room.is_none_or(|room| label.path.first() == Some(&room)));
        Ok(label.map(|label| Described {
            at: Address::of(resource_trait::Resource::new(
                ctx.env().program.as_str(),
                &kind,
                &id,
            )),
            seq: None,
            label: Some(label),
        }))
    }
}
