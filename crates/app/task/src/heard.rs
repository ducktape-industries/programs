//! What task hears: each activity the subscriptions role hands it at an address an open task links
//! (at it, below it or named as related) or in a task's own conversation, a step on each such task;
//! the first open task linking an address subscribes it and the last one lets it go.
use std::collections::BTreeMap;

use ::program::{Error, ExecCtx, QueryCtx};
use messaging_trait::Address;
use store::ends::{Said, WaitEnd};
use subscriber_trait::{Announcement, lineage};
use subscriptions_trait::{Announced, Hears, Place, Went, seated};

use crate::discussed::resource;
use crate::rules::step;
use crate::state::{
    CHANGES_LINKED, COMMITS_LINKED, LINKS, LISTENED, PLACES_LINKED, TASKS, THREADS_LINKED,
};
use crate::{Happened, PageRequest, Stamp, Status, TASK, TaskId, TaskRow, What};

const STATUS: &str = "status";
const PROGRESS: &str = "progress";

struct Direct {
    link: String,
    heard_at: String,
}

#[derive(Default)]
pub(crate) struct Reached {
    at: Option<String>,
    direct: Vec<Direct>,
    related: Vec<String>,
    pub(crate) in_its_own_talk: bool,
}

/// How a wait on a link stands as something settles at the link or below it.
pub(crate) enum Settled {
    ThereItself,
    /// A part of it is over, and its program says the rest is still to come.
    InPart,
    /// Its last part is over: what its program says it came to.
    InWhole(String),
}

impl Reached {
    pub(crate) fn is_at(&self, ctx: &QueryCtx, id: TaskId, link: &str) -> Result<bool, Error> {
        if self.direct.iter().any(|direct| direct.link == link) {
            return Ok(true);
        }
        Ok(self.in_its_own_talk && is_its_own_talk(ctx, id, link)?)
    }

    pub(crate) fn settled(
        &self,
        ctx: &QueryCtx,
        activity: &Announcement,
        link: &str,
    ) -> Result<Settled, Error> {
        let direct = self.direct.iter().filter(|direct| direct.link == link);
        let mut settled = Settled::ThereItself;
        for Direct { heard_at, .. } in direct {
            let one_below_is_over = activity.closed && !activity.addresses.contains(heard_at);
            let below = one_below_is_over.then(|| ducklink::parts(heard_at));
            let said = match below.flatten() {
                Some((program, tail)) => Some(asked(ctx, &program, tail)?),
                None => None,
            };
            settled = match said {
                Some(Said::Ends(WaitEnd::Comes)) => Settled::InPart,
                Some(Said::Ends(WaitEnd::Came { text })) => return Ok(Settled::InWhole(text)),
                _ => return Ok(Settled::ThereItself),
            };
        }
        Ok(settled)
    }
}

fn subscribe_at(ctx: &ExecCtx, at: impl Into<Place>) -> Result<(), Error> {
    match seated(ctx) {
        Some(_) => subscriptions_trait::subscribe(ctx, at, Hears::All).map(drop),
        None => Ok(()),
    }
}

pub(crate) fn named_at(
    ctx: &QueryCtx,
    link: &str,
) -> Result<Option<(Address, Option<u64>)>, Error> {
    let Ok(parsed) = ducklink::Link::parse(link) else {
        return Ok(None);
    };
    let names_a_task = ctx.same_program(&parsed.program, &ctx.env().program)?;
    if names_a_task {
        return Ok(None);
    }
    messaging_trait::named(ctx, link)
}

/// What sets a place heard under a role apart from an address in LISTENED: no program's name begins so.
const BY_ROLE: char = ':';

fn key_of(role: &str, tail: &[String]) -> Option<String> {
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    Some(format!("{BY_ROLE}{}", ducklink::path(role, &tail)?))
}

fn place_of(key: &str) -> Place {
    match key.strip_prefix(BY_ROLE).and_then(ducklink::parts) {
        Some((role, tail)) => Place::Role { role, tail },
        None => Place::Address(key.to_owned()),
    }
}

/// Where what is said at a place is heard, whichever program keeps the conversations then.
fn spoken_at(place: &Address) -> Option<String> {
    let talk = Address::at(place.resource.clone(), place.timeline().to_vec());
    let tail = messaging_trait::link::path(&talk, place.thread());
    key_of(messaging_trait::NAME, &tail)
}

/// Each key a place announced at an address is heard under.
fn keys_at(ctx: &QueryCtx, address: &str) -> Result<Vec<String>, Error> {
    let mut keys = vec![address.to_owned()];
    let named = ducklink::parts(address);
    if let (Some((program, tail)), Some(seat)) = (named, messaging_trait::seated(ctx))
        && ctx.same_program(&program, &seat)?
    {
        keys.extend(key_of(messaging_trait::NAME, &tail));
    }
    Ok(keys)
}

fn heard_at(ctx: &QueryCtx, link: &str) -> Result<Vec<String>, Error> {
    let Ok(parsed) = ducklink::Link::parse(link) else {
        return Ok(Vec::new());
    };
    if messaging_trait::this_chain(ctx).as_ref() != Some(&parsed.chain) {
        return Ok(Vec::new());
    }
    let tail: Vec<&str> = parsed.tail.iter().map(String::as_str).collect();
    let place = named_at(ctx, link)?.map(|(place, _)| place);
    let itself = match ducklink::path(&parsed.program, &tail) {
        Some(named) => subscriber_trait::canonical(ctx, &named)?,
        None => None,
    };
    let spoken = place.and_then(|place| spoken_at(&place));
    Ok(itself.into_iter().chain(spoken).collect())
}

/// The open tasks that link each place, whose own talk takes in what is said there. One kept to an
/// account is told of to nobody.
pub(crate) fn taken_in(
    ctx: &QueryCtx,
    at: &[Address],
) -> Result<Vec<(Address, messaging_trait::Resource)>, Error> {
    let mut taken = Vec::new();
    for place in at {
        let Some(path) = spoken_at(place) else {
            continue;
        };
        let mut tasks = std::collections::BTreeSet::new();
        for (_, id, _) in LISTENED.scan(ctx, LISTENED.prefix_of(&path))? {
            tasks.insert(id);
        }
        for id in tasks {
            if !is_kept(ctx, id)? {
                taken.push((place.clone(), resource(id)));
            }
        }
    }
    Ok(taken)
}

/// Each program a link is heard at, with what it says ends a wait there.
pub(crate) fn ends(ctx: &QueryCtx, link: &str) -> Result<Vec<(String, Said)>, Error> {
    let mut ends = Vec::new();
    for path in heard_at(ctx, link)? {
        if let Some((program, tail)) = named_by(ctx, &path) {
            let said = asked(ctx, &program, tail)?;
            ends.push((program, said));
        }
    }
    Ok(ends)
}

/// The program a kept key names now, and what it names there.
fn named_by(ctx: &QueryCtx, key: &str) -> Option<(String, Vec<String>)> {
    match place_of(key) {
        Place::Address(address) => ducklink::parts(&address),
        Place::Role { role, tail } => {
            let filler = ctx.env().roles.get(&role).cloned();
            filler.map(|filler| (filler, tail))
        }
    }
}

fn asked(ctx: &QueryCtx, program: &str, tail: Vec<String>) -> Result<Said, Error> {
    Ok(match ctx.same_program(program, &ctx.env().program)? {
        true => end(ctx, &tail)?.map_or(Said::Never, Said::Ends),
        false => store::ends::asked(ctx, program, tail)?,
    })
}

/// What ends a wait at one of task's own addresses, as `announce_status` announces it.
pub(crate) fn end(ctx: &QueryCtx, path: &[String]) -> Result<Option<WaitEnd>, Error> {
    let [number] = path else {
        return Ok(None);
    };
    let id = number.parse::<TaskId>().ok();
    let named = id.filter(|id| id.to_string() == *number);
    let Some(task) = named.map(|id| TASKS.get(ctx, &id)).transpose()?.flatten() else {
        return Ok(None);
    };
    if is_kept(ctx, task.id)? {
        return Ok(None);
    }
    Ok(Some(match task.status.is_finished() {
        true => WaitEnd::Came {
            text: status_text(&task),
        },
        false => WaitEnd::Comes,
    }))
}

fn status_text(task: &TaskRow) -> String {
    format!("task {} is now {:?}", task.id, task.status)
}

fn listened(ctx: &QueryCtx, path: &str) -> Result<bool, Error> {
    let first = LISTENED.scan(ctx, LISTENED.prefix_of(&path.to_owned()).limit(1))?;
    Ok(!first.is_empty())
}

pub(crate) fn hear_link(ctx: &ExecCtx, id: TaskId, link: &str) -> Result<(), Error> {
    for path in heard_at(ctx, link)? {
        if !listened(ctx, &path)? {
            subscribe_at(ctx, place_of(&path))?;
        }
        LISTENED.insert(ctx, &(path, id, link.to_owned()));
    }
    Ok(())
}

fn leave(ctx: &ExecCtx, path: String, id: TaskId, link: &str) -> Result<(), Error> {
    LISTENED.remove(ctx, &(path.clone(), id, link.to_owned()));
    if !listened(ctx, &path)? && !is_listened_under_its_name_now(ctx, &path)? {
        subscriptions_trait::unsubscribe(ctx, place_of(&path));
    }
    Ok(())
}

/// The subscriptions role keeps one subscription at an address, whichever name of its program says it.
fn is_listened_under_its_name_now(ctx: &QueryCtx, path: &str) -> Result<bool, Error> {
    let Place::Address(address) = place_of(path) else {
        return Ok(false);
    };
    match subscriber_trait::canonical(ctx, &address)? {
        Some(now) => listened(ctx, &now),
        None => Ok(false),
    }
}

pub(crate) fn unhear_link(ctx: &ExecCtx, id: TaskId, link: &str) -> Result<(), Error> {
    for path in heard_at(ctx, link)? {
        leave(ctx, path, id, link)?;
    }
    Ok(())
}

pub(crate) fn hear_links(ctx: &ExecCtx, id: TaskId, hearing: bool) -> Result<(), Error> {
    for (_, address) in LINKS.scan(ctx, LINKS.prefix_of(&id))? {
        match hearing {
            true => hear_link(ctx, id, &address)?,
            false => unhear_link(ctx, id, &address)?,
        }
    }
    Ok(())
}

fn own_rooms() -> Place {
    let mut tail = messaging_trait::link::path(&Address::of(resource(0)), None);
    tail.pop();
    Place::at_role::<messaging_trait::Op>(tail)
}

pub(crate) fn subscribe(ctx: &ExecCtx) -> Result<(), Error> {
    subscribe_at(ctx, own_rooms())
}

/// The task whose own conversation an address of whoever keeps the conversations stands in.
fn own_room(ctx: &QueryCtx, program: &str, tail: &[String]) -> Result<Option<TaskId>, Error> {
    let Some(seat) = messaging_trait::seated(ctx) else {
        return Ok(None);
    };
    if !ctx.same_program(program, &seat)? {
        return Ok(None);
    }
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    let Some((at, _)) = messaging_trait::link::of(&tail) else {
        return Ok(None);
    };
    let is_a_tasks =
        at.resource.kind == TASK && ctx.same_program(&at.resource.program, &ctx.env().program)?;
    Ok(at.resource.id.parse().ok().filter(|_| is_a_tasks))
}

pub(crate) fn is_its_own_talk(ctx: &QueryCtx, id: TaskId, link: &str) -> Result<bool, Error> {
    let Ok(parsed) = ducklink::Link::parse(link) else {
        return Ok(false);
    };
    let is_here = messaging_trait::this_chain(ctx).as_ref() == Some(&parsed.chain);
    if !is_here {
        return Ok(false);
    }
    let talked_in = match ctx.same_program(&parsed.program, &ctx.env().program)? {
        true => crate::discussed::link(&parsed.tail).and_then(|named| named.id.parse().ok()),
        false => own_room(ctx, &parsed.program, &parsed.tail)?,
    };
    Ok(talked_in == Some(id))
}

/// Whether an answer posted at a link is heard by a task that waits there: one in its own
/// conversation, or in the place messaging finds, which `heard_at` listens at.
pub(crate) fn hears_an_answer(ctx: &QueryCtx, id: TaskId, link: &str) -> Result<bool, Error> {
    match is_its_own_talk(ctx, id, link)? {
        true => Ok(true),
        false => Ok(named_at(ctx, link)?.is_some()),
    }
}

fn reach(
    ctx: &QueryCtx,
    reached: &mut BTreeMap<TaskId, Reached>,
    address: &str,
    direct: bool,
) -> Result<(), Error> {
    for above in lineage(address).unwrap_or_default() {
        for key in keys_at(ctx, &above)? {
            for (_, id, link) in LISTENED.scan(ctx, LISTENED.prefix_of(&key))? {
                let entry = reached.entry(id).or_default();
                match direct {
                    true => {
                        entry.at.get_or_insert_with(|| address.to_owned());
                        let heard_at = above.clone();
                        entry.direct.push(Direct { link, heard_at });
                    }
                    false => entry.related.push(link),
                }
            }
        }
    }
    Ok(())
}

pub(crate) fn announced(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
    let worth_a_step = activity.by.is_some() || activity.settles || activity.asks;
    if !worth_a_step {
        return Ok(());
    }
    let mut reached = BTreeMap::new();
    for address in &activity.addresses {
        reach(ctx, &mut reached, address, true)?;
        let own_room = match ducklink::parts(address) {
            Some((program, tail)) => own_room(ctx, &program, &tail)?,
            None => None,
        };
        if let Some(id) = own_room {
            reached.entry(id).or_default().in_its_own_talk = true;
        }
    }
    for related in &activity.related {
        reach(ctx, &mut reached, related, false)?;
    }
    let by = match activity.by {
        Some(by) => by,
        None => ctx.sender_account()?,
    };
    let at = Stamp {
        by,
        height: ctx.env().height,
        time: ctx.env().time,
    };
    for (id, reached) in reached {
        heard_on(ctx, id, &activity, &reached, at)?;
    }
    Ok(())
}

fn heard_on(
    ctx: &ExecCtx,
    id: TaskId,
    activity: &Announcement,
    reached: &Reached,
    at: Stamp,
) -> Result<(), Error> {
    let Some(mut task) = TASKS.get(ctx, &id)? else {
        return Ok(());
    };
    if task.status.is_finished() {
        return Ok(());
    }
    let first = activity.addresses.first().cloned();
    let address = reached.at.clone().or(first).unwrap_or_default();
    let direct = reached.direct.first().map(|direct| &direct.link);
    let link = direct.or(reached.related.first()).cloned();
    let happened = Happened::Announced {
        address: address.clone(),
        kind: activity.kind.clone(),
        text: activity.text.clone(),
        settles: activity.settles,
        asks: activity.asks,
        event: activity.event.clone(),
    };
    let what = What::Happened { link, happened };
    step(ctx, &mut task, at, what.clone());
    crate::rules::put(ctx, &task)?;
    let woken = crate::waits::woken(ctx, &task, activity, reached)?;
    let told = crate::waits::told(ctx, &task, activity, &address, &woken)?;
    crate::discussed::notify(ctx, &task, at, &what, told)?;
    crate::waits::over(ctx, &task, woken, at)
}

pub(crate) fn own_address(ctx: &QueryCtx, task: TaskId) -> Option<String> {
    let number = task.to_string();
    ducklink::path(&ctx.env().program, &[number.as_str()])
}

pub(crate) fn is_kept(ctx: &QueryCtx, task: TaskId) -> Result<bool, Error> {
    Ok(crate::kept::readers(ctx, task)?.is_some())
}

pub(crate) fn announce_progress(ctx: &ExecCtx, task: &TaskRow) -> Result<(), Error> {
    match is_kept(ctx, task.id)? {
        true => Ok(()),
        false => announce_moved(ctx, task),
    }
}

pub(crate) fn announce_moved(ctx: &ExecCtx, task: &TaskRow) -> Result<(), Error> {
    let Some(address) = own_address(ctx, task.id) else {
        return Ok(());
    };
    let nothing_more_is_told = task.status.is_finished() || is_kept(ctx, task.id)?;
    let moved = Announced {
        addresses: vec![address],
        kind: PROGRESS.to_owned(),
        by: None,
        text: format!("task {} moved on", task.id),
        settles: false,
        asks: false,
        closed: nothing_more_is_told,
        related: Vec::new(),
        event: Vec::new(),
    };
    subscriptions_trait::announce(ctx, moved, None);
    Ok(())
}

pub(crate) fn is_asked_of_another(task: &TaskRow) -> bool {
    let asked_by = task.requester.unwrap_or(task.created.by);
    task.owner.is_some_and(|owner| owner != asked_by)
}

pub(crate) fn announce_asked(ctx: &ExecCtx, task: &TaskRow) -> Result<(), Error> {
    let is_asked = is_asked_of_another(task) && !task.status.is_finished();
    if !is_asked {
        return Ok(());
    }
    if is_kept(ctx, task.id)? {
        return Ok(());
    }
    if let Some(address) = own_address(ctx, task.id) {
        let asked = Announced {
            event: abi::encode(&task.status),
            ..Went::Asked.at(address, status_text(task))
        };
        subscriptions_trait::announce(ctx, asked, None);
    }
    Ok(())
}

fn done_to_it(was: Status, now: Status) -> &'static str {
    match (was, now) {
        (_, Status::Done) => Went::Ended.word(),
        (_, Status::Cancelled) => Went::Withdrawn.word(),
        (Status::Todo, Status::Active) => Went::Started.word(),
        (Status::Waiting, Status::Active) => "resumed",
        (Status::Done | Status::Cancelled, Status::Active) => "reopened",
        _ => STATUS,
    }
}

pub(crate) fn announce_status(
    ctx: &ExecCtx,
    task: &TaskRow,
    was: Status,
    at: Stamp,
) -> Result<(), Error> {
    if is_kept(ctx, task.id)? {
        return Ok(());
    }
    let Some(address) = own_address(ctx, task.id) else {
        return Ok(());
    };
    let announced = Announced {
        addresses: vec![address],
        kind: done_to_it(was, task.status).to_owned(),
        by: Some(at.by),
        text: status_text(task),
        settles: task.status.is_finished(),
        asks: task.status == Status::Cancelled,
        closed: task.status.is_finished(),
        related: Vec::new(),
        event: abi::encode(&task.status),
    };
    subscriptions_trait::announce(ctx, announced, None);
    Ok(())
}

pub(crate) const OLD_LINKS: &[&str] = &[
    CHANGES_LINKED.prefix(),
    COMMITS_LINKED.prefix(),
    PLACES_LINKED.prefix(),
    THREADS_LINKED.prefix(),
];

pub(crate) fn hear_a_page(ctx: &ExecCtx, page: &PageRequest) -> Result<Option<Vec<u8>>, Error> {
    let listed = LINKS.range(ctx, page)?;
    for (id, address) in listed.items {
        let open = TASKS
            .get(ctx, &id)?
            .is_some_and(|task| !task.status.is_finished());
        if open {
            hear_link(ctx, id, &address)?;
        }
    }
    Ok(listed.next)
}

pub(crate) fn leave_a_page_no_link_names(
    ctx: &ExecCtx,
    page: &PageRequest,
) -> Result<Option<Vec<u8>>, Error> {
    let listed = LISTENED.range(ctx, page)?;
    for (path, id, link) in listed.items {
        let named = heard_at(ctx, &link)?.contains(&path);
        if !named {
            leave(ctx, path, id, &link)?;
        }
    }
    Ok(listed.next)
}
