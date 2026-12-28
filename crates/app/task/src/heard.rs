//! What task hears: each activity the subscriptions role hands it at an address an open task links
//! (at it, below it or named as related) or in a task's own conversation, a step on each such task;
//! the first open task linking an address subscribes it and the last one lets it go.
use std::collections::BTreeMap;

use ::program::{
    Error, ExecCtx, ProgramId, QueryCtx, Reply as Wanted, unauthorized, unexpected_reply,
};
use conversations_contract::Address;
use store::ends::{Said, WaitEnd};
use subscriptions_contract::{Announced, Announcement, Went, lineage};

use crate::discussed::{cover, notify, resource};
use crate::rules::step;
use crate::state::{
    CHANGES_LINKED, COMMITS_LINKED, LINKS, LISTENED, PLACES_LINKED, TASKS, THREADS_LINKED,
};
use crate::{Happened, Op, PageRequest, Stamp, Status, TaskId, TaskRow, What, task_talked_in};

const STATUS: &str = "status";
const PROGRESS: &str = "progress";

const BRIDGED: [&str; 4] = [
    forge_contract::PROGRAM,
    conversations_contract::PROGRAM,
    compute::PROGRAM,
    crate::PROGRAM,
];

struct Heard {
    paths: Vec<String>,
    place: Option<Address>,
}

struct Direct {
    link: String,
    heard_at: String,
}

#[derive(Default)]
pub(crate) struct Reached {
    at: Option<String>,
    direct: Vec<Direct>,
    related: Vec<String>,
    in_its_own_talk: bool,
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
            let said = match one_below_is_over {
                true => said_at(ctx, heard_at)?,
                false => None,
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

fn seated(ctx: &QueryCtx) -> Option<ProgramId> {
    subscriptions_contract::seated(ctx.env())
}

fn subscriptions(ctx: &ExecCtx, op: &subscriptions_contract::Op) {
    if let Some(seat) = seated(ctx) {
        ctx.emit(seat, op, Wanted::None);
    }
}

fn deliver() -> Vec<u8> {
    let activity = Announcement {
        n: 0,
        addresses: Vec::new(),
        kind: String::new(),
        by: None,
        height: 0,
        text: String::new(),
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: Vec::new(),
    };
    vec![abi::encode(&Op::Announced(activity))[0]]
}

pub(crate) fn named_at(
    ctx: &QueryCtx,
    link: &str,
) -> Result<Option<(Address, Option<u64>)>, Error> {
    let Ok(parsed) = ducklink::Link::parse(link) else {
        return Ok(None);
    };
    let names_a_task = ctx.same_program(&parsed.program, crate::PROGRAM)?;
    if names_a_task {
        return Ok(None);
    }
    let program = conversations_contract::PROGRAM;
    let asked = conversations_contract::Query::LinkedAt {
        link: link.to_owned(),
    };
    match ctx.query::<_, conversations_contract::Reply>(program, &asked)? {
        conversations_contract::Reply::LinkedAt(named) => Ok(named),
        other => Err(unexpected_reply(program, "LinkedAt", &other)),
    }
}

fn spoken_at(place: &Address) -> Option<String> {
    let talk = Address::at(place.resource.clone(), place.timeline().to_vec());
    let tail = conversations_contract::link::path(&talk, place.thread());
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    ducklink::path(conversations_contract::PROGRAM, &tail)
}

fn place_at(ctx: &QueryCtx, address: &str) -> Result<Option<Address>, Error> {
    let Some((program, tail)) = ducklink::parts(address) else {
        return Ok(None);
    };
    if !ctx.same_program(&program, conversations_contract::PROGRAM)? {
        return Ok(None);
    }
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    let Some((mut at, thread)) = conversations_contract::link::of(&tail) else {
        return Ok(None);
    };
    at.anchor
        .extend(Address::in_thread(at.resource.clone(), thread).anchor);
    Ok(Some(at))
}

fn heard_as(ctx: &QueryCtx, link: &str) -> Result<Heard, Error> {
    let unheard = Heard {
        paths: Vec::new(),
        place: None,
    };
    let Ok(parsed) = ducklink::Link::parse(link) else {
        return Ok(unheard);
    };
    let here = conversations_contract::this_chain(ctx);
    if here.as_ref() != Some(&parsed.chain) {
        return Ok(unheard);
    }
    let tail: Vec<&str> = parsed.tail.iter().map(String::as_str).collect();
    let place = named_at(ctx, link)?.map(|(place, _)| place);
    let spoken = place.as_ref().and_then(spoken_at);
    let mut paths = Vec::new();
    for named in ducklink::path(&parsed.program, &tail)
        .into_iter()
        .chain(spoken)
    {
        let Some(path) = subscriptions_contract::canonical(ctx, &named)? else {
            continue;
        };
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
    Ok(Heard { paths, place })
}

/// Each path a link is heard at, with what its own program says ends a wait there.
pub(crate) fn ends(ctx: &QueryCtx, link: &str) -> Result<Vec<(String, Said)>, Error> {
    let mut ends = Vec::new();
    for path in heard_as(ctx, link)?.paths {
        if let Some(said) = said_at(ctx, &path)? {
            ends.push((path, said));
        }
    }
    Ok(ends)
}

fn said_at(ctx: &QueryCtx, path: &str) -> Result<Option<Said>, Error> {
    let Some((program, tail)) = ducklink::parts(path) else {
        return Ok(None);
    };
    Ok(Some(
        match ctx.same_program(&program, &ctx.env().program)? {
            true => end(ctx, &tail)?.map_or(Said::Never, Said::Ends),
            false => store::ends::asked(ctx, &program, tail)?,
        },
    ))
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
    let heard = heard_as(ctx, link)?;
    for path in heard.paths {
        if !listened(ctx, &path)? {
            let subscribe = subscriptions_contract::Op::Subscribe {
                address: path.clone(),
                deliver: deliver(),
            };
            subscriptions(ctx, &subscribe);
        }
        LISTENED.insert(ctx, &(path, id, link.to_owned()));
    }
    if let Some(place) = heard.place {
        cover(ctx, id, place, true);
    }
    Ok(())
}

fn leave(ctx: &ExecCtx, path: String, id: TaskId, link: &str) -> Result<(), Error> {
    LISTENED.remove(ctx, &(path.clone(), id, link.to_owned()));
    let by_another_link = LISTENED.prefix_of(&(path.clone(), id)).limit(1);
    let covered = !LISTENED.scan(ctx, by_another_link)?.is_empty();
    let place = match covered {
        true => None,
        false => place_at(ctx, &path)?,
    };
    if let Some(place) = place {
        cover(ctx, id, place, false);
    }
    if !listened(ctx, &path)? {
        let unsubscribe = subscriptions_contract::Op::Unsubscribe { address: path };
        subscriptions(ctx, &unsubscribe);
    }
    Ok(())
}

pub(crate) fn unhear_link(ctx: &ExecCtx, id: TaskId, link: &str) -> Result<(), Error> {
    for path in heard_as(ctx, link)?.paths {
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

fn own_rooms() -> Option<String> {
    let mut tail = conversations_contract::link::path(&Address::of(resource(0)), None);
    tail.pop();
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    ducklink::path(conversations_contract::PROGRAM, &tail)
}

pub(crate) fn subscribe(ctx: &ExecCtx) {
    if let Some(rooms) = own_rooms() {
        let subscribe = subscriptions_contract::Op::Subscribe {
            address: rooms,
            deliver: deliver(),
        };
        subscriptions(ctx, &subscribe);
    }
}

#[allow(deprecated)]
fn unwatch(ctx: &ExecCtx) {
    let changes = forge_contract::Op::DropWatch;
    ctx.emit(forge_contract::PROGRAM, &changes, Wanted::Wanted);
    let posts = conversations_contract::Op::DropWatches;
    ctx.emit(conversations_contract::PROGRAM, &posts, Wanted::Wanted);
}

fn unbridge(ctx: &ExecCtx) -> Result<(), Error> {
    for program in BRIDGED {
        let Some(root) = ducklink::path(program, &[]) else {
            continue;
        };
        if !listened(ctx, &root)? {
            let unsubscribe = subscriptions_contract::Op::Unsubscribe { address: root };
            subscriptions(ctx, &unsubscribe);
        }
    }
    Ok(())
}

fn talked_in(ctx: &QueryCtx, program: &str, tail: &[String]) -> Result<Option<TaskId>, Error> {
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    let talked_in = task_talked_in(program, &tail, |one, other| ctx.same_program(one, other))?;
    Ok(talked_in.map(|(task, _)| task))
}

fn own_room(ctx: &QueryCtx, address: &str) -> Result<Option<TaskId>, Error> {
    let Some((program, tail)) = ducklink::parts(address) else {
        return Ok(None);
    };
    match ctx.same_program(&program, conversations_contract::PROGRAM)? {
        true => talked_in(ctx, &program, &tail),
        false => Ok(None),
    }
}

pub(crate) fn is_its_own_talk(ctx: &QueryCtx, id: TaskId, link: &str) -> Result<bool, Error> {
    let Ok(parsed) = ducklink::Link::parse(link) else {
        return Ok(false);
    };
    let is_here = conversations_contract::this_chain(ctx).as_ref() == Some(&parsed.chain);
    if !is_here {
        return Ok(false);
    }
    Ok(talked_in(ctx, &parsed.program, &parsed.tail)? == Some(id))
}

/// Whether an answer posted at a link is heard by a task that waits there: one in its own
/// conversation, or in the place conversations finds, which `heard_as` listens at.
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
        for (_, id, link) in LISTENED.scan(ctx, LISTENED.prefix_of(&above))? {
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
    Ok(())
}

pub(crate) fn announced(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
    let from_the_role = match seated(ctx) {
        Some(seat) => ctx.sent_by_program(&seat)?,
        None => false,
    };
    if !from_the_role {
        return Err(unauthorized(
            "only the subscriptions role hands task an activity",
        ));
    }
    let worth_a_step = activity.by.is_some() || activity.settles || activity.asks;
    if !worth_a_step {
        return Ok(());
    }
    let mut reached = BTreeMap::new();
    for address in &activity.addresses {
        reach(ctx, &mut reached, address, true)?;
        if let Some(id) = own_room(ctx, address)? {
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
    notify(ctx, &task, at, &what, woken.tells())?;
    crate::waits::wake(ctx, &task, activity, &address, woken, at)
}

pub(crate) fn own_address(ctx: &QueryCtx, task: TaskId) -> Option<String> {
    let number = task.to_string();
    ducklink::path(&ctx.env().program, &[number.as_str()])
}

fn is_kept(ctx: &QueryCtx, task: TaskId) -> Result<bool, Error> {
    Ok(crate::kept::readers(ctx, task)?.is_some())
}

fn announce(ctx: &ExecCtx, announced: Announced) {
    if let Some(seat) = seated(ctx) {
        let announce = subscriptions_contract::Op::Announce(announced);
        ctx.emit(seat, &announce, Wanted::Wanted);
    }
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
    announce(ctx, moved);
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
        announce(ctx, asked);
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
    announce(ctx, announced);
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
    if listed.next.is_none() {
        unbridge(ctx)?;
        unwatch(ctx);
    }
    Ok(listed.next)
}

pub(crate) fn leave_a_page_no_link_names(
    ctx: &ExecCtx,
    page: &PageRequest,
) -> Result<Option<Vec<u8>>, Error> {
    let listed = LISTENED.range(ctx, page)?;
    for (path, id, link) in listed.items {
        let named = heard_as(ctx, &link)?.paths.contains(&path);
        if !named {
            leave(ctx, path, id, &link)?;
        }
    }
    Ok(listed.next)
}
