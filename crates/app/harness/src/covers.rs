//! The places each resource covers, as its own program says (`Covers`): a conversation bound to the
//! resource whole hears and posts there, after one bound to the place itself, and a message it hears
//! there and the resource's notice of it reach it once, whichever comes first.
use ::program::{Error, ExecCtx, QueryCtx, unauthorized, unexpected_reply};
use conversations_contract::{MsgRow, Resource};
use identity_contract::AccountNumber;
use store::{Map, Set};

use crate::agents::thread;
use crate::state::BOUND;
use crate::{Place, ThreadRow};

pub(crate) const COVERS: Map<(String, String), Place> = Map::new("covers/");
pub(crate) const COVERED: Set<(String, String)> = Set::new("covered/");
pub(crate) const ONCE: Map<(u64, String, u64), bool> = Map::new("once/");

fn by(resource: &Resource) -> String {
    Place::of(conversations_contract::Address::of(resource.clone()), None).key()
}

pub(crate) fn covers(
    ctx: &ExecCtx,
    resource: Resource,
    place: Place,
    covered: bool,
) -> Result<(), Error> {
    if !crate::gate::from_its_program(ctx, &resource)? {
        return Err(unauthorized(format!(
            "only {} says what its {} {} covers, as itself",
            resource.program, resource.kind, resource.id
        )));
    }
    let (by, at) = (by(&resource), place.key());
    if covered {
        COVERS.put(ctx, &(by.clone(), at.clone()), &place);
        COVERED.insert(ctx, &(at, by));
    } else {
        COVERS.remove(ctx, &(by.clone(), at.clone()));
        COVERED.remove(ctx, &(at, by));
    }
    Ok(())
}

pub(crate) fn covering(
    ctx: &QueryCtx,
    agent: AccountNumber,
    key: &str,
) -> Result<Option<ThreadRow>, Error> {
    for (_, by) in COVERED.scan(ctx, COVERED.prefix_of(&key.to_owned()))? {
        let Some(bound) = BOUND.get(ctx, &(agent, by))? else {
            continue;
        };
        let row = thread(ctx, bound.thread)?;
        if !row.closed {
            return Ok(Some(row));
        }
    }
    Ok(None)
}

pub(crate) fn covered(ctx: &QueryCtx, whole: &Place) -> Result<Vec<Place>, Error> {
    let covered = COVERS.scan(ctx, COVERS.prefix_of(&whole.key()))?;
    Ok(covered.into_iter().map(|(_, place)| place).collect())
}

pub(crate) fn covered_by(ctx: &QueryCtx, wholes: &[Place], keys: &[String]) -> bool {
    let covers = |by: String, at: &String| COVERS.has(ctx, &(by, at.clone()));
    (wholes.iter()).any(|whole| keys.iter().any(|at| covers(whole.key(), at)))
}

pub(crate) fn told_already(
    ctx: &ExecCtx,
    row: &ThreadRow,
    said: &MsgRow,
    covered: bool,
) -> Result<bool, Error> {
    let by_notice = said.notice().is_some();
    let message = match said.notice() {
        Some(notice) => match notice.link.as_deref() {
            Some(link) => covered_message(ctx, row, link)?,
            None => None,
        },
        None if covered => Some((crate::rooms::address(said)?.resource.key(), said.seq)),
        None => None,
    };
    let Some((resource, seq)) = message else {
        return Ok(false);
    };
    let key = (row.id, resource, seq);
    match ONCE.get(ctx, &key)? {
        Some(noticed) if noticed != by_notice => {
            ONCE.remove(ctx, &key);
            Ok(true)
        }
        _ => {
            ONCE.put(ctx, &key, &by_notice);
            Ok(false)
        }
    }
}

fn covered_message(
    ctx: &QueryCtx,
    row: &ThreadRow,
    link: &str,
) -> Result<Option<(String, u64)>, Error> {
    let Some((resource, seq)) = message_of(ctx, link)? else {
        return Ok(None);
    };
    let Some(said) = crate::reading::message_for(ctx, row.agent, resource.clone(), seq) else {
        return Ok(None);
    };
    let places = crate::agents::places_of(&crate::rooms::room(&said), said.thread)?;
    let heard = crate::conversations::heard_at(ctx, row.agent, &places)?;
    let heard_here = heard.is_some_and(|(found, _, covered)| covered && found.id == row.id);
    Ok(heard_here.then(|| (resource.key(), seq)))
}

pub(crate) fn message_of(ctx: &QueryCtx, link: &str) -> Result<Option<(Resource, u64)>, Error> {
    let Ok(parsed) = ducklink::Link::parse(link) else {
        return Ok(None);
    };
    if ctx.same_program(&parsed.program, conversations_contract::PROGRAM)? {
        let tail: Vec<&str> = parsed.tail.iter().map(String::as_str).collect();
        return Ok(match conversations_contract::link::of(&tail) {
            Some((at, Some(seq))) => Some((crate::place_names::resource(ctx, at.resource)?, seq)),
            _ => None,
        });
    }
    let asked = conversations_contract::Query::Linked {
        link: link.to_owned(),
    };
    match crate::place_names::ask(ctx, &asked)? {
        conversations_contract::Reply::Linked(Some((resource, Some(seq)))) => {
            Ok(Some((resource, seq)))
        }
        conversations_contract::Reply::Linked(_) => Ok(None),
        other => Err(unexpected_reply(
            conversations_contract::PROGRAM,
            "Linked",
            &other,
        )),
    }
}

pub(crate) fn released(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    for (key, _) in ONCE.scan(ctx, ONCE.prefix_of(&id))? {
        ONCE.remove(ctx, &key);
    }
    Ok(())
}
