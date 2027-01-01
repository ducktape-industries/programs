//! A post can be an answer at its own thread or in the conversation of the work.
//! Subscribe to those places only. The numbers already there at the ask distinguish
//! two acts in the same block and keep a late announcement from answering a new question.
use ::program::{Error, ExecCtx, Principal, QueryCtx, invalid, wrong_state};
use messaging_trait::{Address, Message, Posted, Resource};
use resource_trait::What;
use subscriber_trait::Announcement;
use subscriptions_trait::{Hears, Place};

use crate::state::{ABOUT, HEARS, MOVED, NAMES, PLACES};
use crate::{PageRequest, Request, Response, Subject};

pub(crate) type Places = Vec<(Address, Option<u64>)>;

fn post(ctx: &ExecCtx, link: &str, field: &str) -> Result<(Address, Message), Error> {
    let missing = || {
        invalid(format!(
            "{field} must link the exact original message you can read on this network, not just a task, page or room"
        ))
    };
    let Some((at, Some(seq))) = messaging_trait::named(ctx, link)? else {
        return Err(missing());
    };
    let reader = ctx.reads_for().is_none().then_some(ctx.sender_account()?);
    let message = messaging_trait::messages(
        ctx,
        at.threaded(None),
        Some(seq),
        reader,
        PageRequest::first(1),
    )?
    .items
    .into_iter()
    .find(|m| m.seq == seq)
    .filter(|m| !m.deleted && m.place.as_ref().is_none_or(|p| !p.sealed))
    .ok_or_else(missing)?;
    Ok((at, message))
}

fn object(ctx: &QueryCtx, resource: &Resource) -> Result<Option<String>, Error> {
    let what = What::Object {
        kind: resource.kind.clone(),
        id: resource.id.clone(),
        part: Vec::new(),
    };
    let program = NAMES.now(ctx, &resource.program)?;
    let described = resource_trait::describe(ctx, &program, what)?.flatten();
    Ok(described.and_then(|d| d.label).map(|label| label.title))
}

pub(crate) fn title(ctx: &QueryCtx, n: u64) -> Option<String> {
    let resource = match PLACES.get(ctx, &n).ok()? {
        Some(places) => places.into_iter().next()?.0.resource,
        None => {
            let Subject::Decision(d) = crate::state::APPROVALS.get(ctx, &n).ok()??.target else {
                return None;
            };
            messaging_trait::named(ctx, &d.about).ok()??.0.resource
        }
    };
    if resource.kind == rooms_trait::ROOM {
        return None;
    }
    object(ctx, &resource).ok().flatten()
}

pub(super) fn places(ctx: &ExecCtx, from: &str, about: &str) -> Result<Places, Error> {
    let (origin, _) = post(ctx, from, "from")?;
    let missing = || {
        invalid(
            "about must link the work on this network; without a task or other work use the post it came from",
        )
    };
    let (at, seq) = messaging_trait::named(ctx, about)?.ok_or_else(missing)?;
    let work = if at.resource.kind == rooms_trait::ROOM {
        if seq.is_none() {
            return Err(missing());
        }
        at
    } else {
        if resource_trait::access(ctx, &at.resource)?.is_none() {
            return Err(missing());
        }
        Address::of(at.resource)
    };
    let mut places = vec![work];
    if places[0] != origin {
        places.push(origin);
    }
    let heads = messaging_trait::heads(ctx, places.iter().map(|at| at.resource.clone()).collect())?;
    places
        .into_iter()
        .map(|at| {
            let head = heads
                .iter()
                .find(|h| h.at.resource == at.resource)
                .ok_or_else(missing)?;
            Ok((at, head.newest))
        })
        .collect()
}

fn stored_path(ctx: &QueryCtx, at: &Address) -> Result<Vec<String>, Error> {
    let mut at = at.clone();
    at.resource.program = NAMES.stored(ctx, &at.resource.program)?;
    Ok(messaging_trait::link::path(&at.threaded(None), at.thread()))
}

fn key(ctx: &QueryCtx, at: &Address) -> Result<String, Error> {
    let tail = stored_path(ctx, at)?;
    let names: Vec<_> = tail.iter().map(String::as_str).collect();
    ducklink::path(messaging_trait::NAME, &names)
        .ok_or_else(|| invalid("this conversation has no address"))
}

fn subscription(ctx: &QueryCtx, at: &Address) -> Result<Place, Error> {
    Ok(Place::Role {
        role: messaging_trait::NAME.to_owned(),
        tail: stored_path(ctx, at)?,
    })
}

fn listens(ctx: &QueryCtx, place: &String) -> Result<bool, Error> {
    Ok(!HEARS
        .range_of(ctx, place, &PageRequest::first(1))?
        .items
        .is_empty())
}

pub(super) fn same_work(ctx: &QueryCtx, n: u64, places: &Places) -> Result<bool, Error> {
    let Some(old) = PLACES.get(ctx, &n)? else {
        return Ok(false);
    };
    Ok(key(ctx, &old[0].0)? == key(ctx, &places[0].0)?)
}

pub(super) fn listen(ctx: &ExecCtx, n: u64, signers: &[u64], places: &Places) -> Result<(), Error> {
    let work = key(ctx, &places[0].0)?;
    for who in signers {
        let item = (work.clone(), *who);
        if let Some(other) = ABOUT.get(ctx, &item)?.filter(|other| *other != n) {
            let asker = crate::rules::found(ctx, other)?.asker;
            return Err(wrong_state(format!(
                "account {asker} already asks {who} decision {other} about this work. Have that asker combine both questions in one decision with instead_of: {other}"
            )));
        }
        ABOUT.put(ctx, &item, &n);
    }
    for (at, _) in places {
        let place = key(ctx, at)?;
        if !listens(ctx, &place)? {
            subscriptions_trait::subscribe(ctx, subscription(ctx, at)?, Hears::All)?;
        }
        for who in signers {
            HEARS.insert(ctx, &(place.clone(), *who, n));
        }
    }
    PLACES.put(ctx, &n, places);
    Ok(())
}

pub(crate) fn forget(ctx: &ExecCtx, approval: &Request) -> Result<(), Error> {
    if !matches!(approval.target, Subject::Decision(_)) {
        return Ok(());
    }
    let n = approval.n;
    let Some(places) = PLACES.get(ctx, &n)? else {
        return Ok(());
    };
    for (i, (at, _)) in places.iter().enumerate() {
        let place = key(ctx, at)?;
        for who in &approval.signers {
            if i == 0 {
                ABOUT.remove(ctx, &(place.clone(), *who));
            }
            HEARS.remove(ctx, &(place.clone(), *who, n));
        }
        if !listens(ctx, &place)? {
            subscriptions_trait::unsubscribe(ctx, subscription(ctx, at)?);
        }
    }
    PLACES.remove(ctx, &n);
    Ok(())
}

fn follows(ctx: &QueryCtx, n: u64, resource: &Resource, seq: u64) -> Result<Option<bool>, Error> {
    let Some(places) = PLACES.get(ctx, &n)? else {
        return Ok(None);
    };
    let here = key(ctx, &Address::of(resource.clone()))?;
    for (at, newest) in places {
        if key(ctx, &Address::of(at.resource))? == here {
            return Ok(Some(newest.is_none_or(|last| seq > last)));
        }
    }
    Ok(None)
}

pub(super) fn author(ctx: &ExecCtx, n: u64, link: &str) -> Result<u64, Error> {
    let (at, msg) = post(ctx, link, "at")?;
    let is_new = match follows(ctx, n, &at.resource, msg.seq)? {
        Some(after) => after,
        None => MOVED.get(ctx, &n)?.is_some_and(|asked| msg.time > asked),
    };
    let is_reply = is_new && msg.notice().is_none();
    match msg.author {
        Principal::Account(by) if is_reply => Ok(by),
        _ => Err(invalid(
            "link a reply written by somebody asked after the decision, not an earlier post or a notice",
        )),
    }
}

pub(crate) fn heard(ctx: &ExecCtx, activity: &Announcement) -> Result<(), Error> {
    let (Some(by), Some(address), Some(seat)) = (
        activity.by,
        activity.addresses.first(),
        messaging_trait::seated(ctx),
    ) else {
        return Ok(());
    };
    let Some((program, tail)) = ducklink::parts(address) else {
        return Ok(());
    };
    let is_post =
        activity.kind == messaging_trait::POSTED_KIND && ctx.same_program(&program, &seat)?;
    if !is_post {
        return Ok(());
    }
    let segments: Vec<_> = tail.iter().map(String::as_str).collect();
    let Some((place, thread)) = messaging_trait::link::of(&segments) else {
        return Ok(());
    };
    let Ok(posted) = abi::decode::<Posted>(&activity.event) else {
        return Ok(());
    };
    let matches_post = !posted.notice
        && posted.author == Principal::Account(by)
        && posted.thread == thread
        && posted.resource == place.resource;
    if !matches_post {
        return Ok(());
    }
    let mut possible = std::collections::BTreeSet::new();
    let exact = place.threaded(thread);
    let mut reached = vec![exact.clone()];
    let also_work = place.resource.kind != rooms_trait::ROOM && !exact.anchor.is_empty();
    if also_work {
        reached.push(Address::of(place.resource.clone()));
    }
    for at in reached {
        let candidates = HEARS.range_of(ctx, &(key(ctx, &at)?, by), &PageRequest::first(2))?;
        for (_, _, n) in candidates.items {
            possible.insert(n);
        }
    }
    if possible.len() != 1 {
        return Ok(());
    }
    let Some(n) = possible.pop_first() else {
        return Ok(());
    };
    if follows(ctx, n, &place.resource, posted.seq)? != Some(true) {
        return Ok(());
    }
    let tail = messaging_trait::link::path(&place, Some(posted.seq));
    let parts: Vec<_> = tail.iter().map(String::as_str).collect();
    let link = ducklink::path(&seat, &parts).and_then(|address| {
        ducklink::on_chain(&messaging_trait::this_chain(ctx)?.authority(), &address)
    });
    let Some(at) = link else {
        return Ok(());
    };
    super::record(ctx, super::open(ctx, n)?, by, Response::Said { at })
}
