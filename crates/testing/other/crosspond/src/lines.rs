//! The links, each one record under its number, and what is read of them.
use std::collections::{BTreeMap, BTreeSet};

use abi::carrier::crosspond::{Link, LinkId};
use abi::{NetworkId, role};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use crosspond_role::Listed;
use program::schema::Table;
use program::{Error, ExecCtx, QueryCtx, invalid, not_found, unauthorized, wrong_state};
use store::{Item, Map};

use crate::packets::{Packet, ended};

const LINES: Map<LinkId, Line> = Map::new("line/");
pub(crate) const HOME: Item<NetworkId> = Item::new("home");

pub(crate) const TABLES: &[Table] = &[LINES.table(), HOME.table()];

const MAX_PAGE: usize = 64;

/// One link, and all that went over it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Line {
    pub network: NetworkId,
    pub name: String,
    pub peer: LinkId,
    pub is_closed: bool,
    /// The roles here that take what comes over it.
    pub takes: BTreeSet<String>,
    /// The packets that went, the first of which is number 1.
    pub packets: Vec<Packet>,
}

pub(crate) type Page<T> = (Vec<T>, Option<LinkId>);

pub(crate) fn by_the_vote(ctx: &ExecCtx) -> Result<(), Error> {
    let vote = ctx.env().role(role::VALIDATORS)?.clone();
    match ctx.sent_by_program(&vote)? {
        true => Ok(()),
        false => Err(unauthorized("only the validators' vote does this here")),
    }
}

pub(crate) fn line(ctx: &QueryCtx, id: LinkId) -> Result<Line, Error> {
    let line = LINES.get(ctx, &id)?;
    line.ok_or_else(|| not_found(format!("no link {id}")))
}

pub(crate) fn open(ctx: &QueryCtx, id: LinkId) -> Result<Line, Error> {
    let line = line(ctx, id)?;
    match line.is_closed {
        true => Err(wrong_state(format!(
            "link {id} to {} is closed for good",
            line.name
        ))),
        false => Ok(line),
    }
}

pub(crate) fn put(ctx: &ExecCtx, id: LinkId, line: &Line) {
    LINES.put(ctx, &id, line);
}

pub(crate) fn tie(
    ctx: &ExecCtx,
    network: NetworkId,
    name: String,
    peer: LinkId,
    takes: Vec<String>,
) -> Result<(), Error> {
    by_the_vote(ctx)?;
    let last = LINES.all(ctx)?.last().map_or(0, |(id, _)| *id);
    let id = last + 1;
    let line = Line {
        network,
        name,
        peer,
        is_closed: false,
        takes: takes.into_iter().collect(),
        packets: Vec::new(),
    };
    put(ctx, id, &line);
    ctx.set_return_data(abi::encode(&id));
    Ok(())
}

pub(crate) fn open_like(ctx: &ExecCtx, role: String, like: Vec<String>) -> Result<(), Error> {
    by_the_vote(ctx)?;
    if like.is_empty() {
        return Err(invalid(
            "like names no role, so no network would use the new one",
        ));
    }
    for (id, mut line) in LINES.all(ctx)? {
        let reaches_one = like.iter().any(|role| line.takes.contains(role));
        if reaches_one & !line.is_closed {
            line.takes.insert(role.clone());
            put(ctx, id, &line);
        }
    }
    Ok(())
}

pub(crate) fn close_all(ctx: &ExecCtx) -> Result<(), Error> {
    by_the_vote(ctx)?;
    for (id, line) in LINES.all(ctx)? {
        shut(ctx, id, line)?;
    }
    Ok(())
}

pub(crate) fn close(ctx: &ExecCtx, id: LinkId) -> Result<(), Error> {
    by_the_vote(ctx)?;
    let line = open(ctx, id)?;
    shut(ctx, id, line)
}

fn shut(ctx: &ExecCtx, id: LinkId, mut line: Line) -> Result<(), Error> {
    if line.is_closed {
        return Ok(());
    }
    line.is_closed = true;
    line.takes.clear();
    for (at, packet) in line.packets.iter_mut().enumerate() {
        ended(ctx, (id, at as u64 + 1), packet)?;
    }
    put(ctx, id, &line);
    Ok(())
}

fn row(line: Line) -> Link {
    Link {
        network: line.network,
        peer: Some(line.peer),
        name: line.name,
        epoch_length: 0,
        trusted: 0,
        header: None,
        next_in: 1,
        next_out: line.packets.len() as u64 + 1,
        refused: None,
        closed: line.is_closed,
        validators: Vec::new(),
    }
}

pub(crate) fn link(ctx: &QueryCtx, id: LinkId) -> Result<Option<Link>, Error> {
    Ok(LINES.get(ctx, &id)?.map(row))
}

/// The links that `is_asked` picks, after `after`, at most `limit`.
fn page(
    ctx: &QueryCtx,
    after: Option<LinkId>,
    limit: Option<u32>,
    is_asked: impl Fn(&Line) -> bool,
) -> Result<Page<(LinkId, Line)>, Error> {
    let most = limit.map_or(MAX_PAGE, |limit| (limit as usize).clamp(1, MAX_PAGE));
    let every = LINES.all(ctx)?.into_iter();
    let asked = every.filter(|(id, line)| (Some(*id) > after) & is_asked(line));
    let mut found: Vec<(LinkId, Line)> = asked.take(most + 1).collect();
    let goes_on = found.len() > most;
    found.truncate(most);
    let next = found.last().filter(|_| goes_on).map(|(id, _)| *id);
    Ok((found, next))
}

fn numbers((found, next): Page<(LinkId, Line)>) -> Page<LinkId> {
    (found.into_iter().map(|(id, _)| id).collect(), next)
}

pub(crate) fn to(
    ctx: &QueryCtx,
    network: NetworkId,
    after: Option<LinkId>,
    limit: Option<u32>,
) -> Result<Page<LinkId>, Error> {
    let leads_there = |line: &Line| line.network == network;
    Ok(numbers(page(ctx, after, limit, leads_there)?))
}

pub(crate) fn taken_from(
    ctx: &QueryCtx,
    role: &str,
    after: Option<LinkId>,
    limit: Option<u32>,
) -> Result<Page<LinkId>, Error> {
    let is_taken = |line: &Line| line.takes.contains(role);
    Ok(numbers(page(ctx, after, limit, is_taken)?))
}

pub(crate) fn listed(
    ctx: &QueryCtx,
    after: Option<LinkId>,
    limit: Option<u32>,
) -> Result<Page<Listed>, Error> {
    let (found, next) = page(ctx, after, limit, |_| true)?;
    let listed = found.into_iter().map(|(link, line)| Listed {
        link,
        network: line.network,
        name: line.name,
        closed: line.is_closed,
        refused: None,
        roles: line.takes.into_iter().collect(),
    });
    Ok((listed.collect(), next))
}

/// What each linked network goes by here: the name of its first link, or that and the start of its id
/// where another network came by the name before.
pub(crate) fn called(ctx: &QueryCtx) -> Result<BTreeMap<String, NetworkId>, Error> {
    let mut called = BTreeMap::new();
    for (_, line) in LINES.all(ctx)? {
        let is_named = called.values().any(|network| *network == line.network);
        if is_named {
            continue;
        }
        let name = match called.contains_key(&line.name) {
            true => format!("{}-{}", line.name, abi::hex(&line.network[..4])),
            false => line.name,
        };
        called.insert(name, line.network);
    }
    Ok(called)
}
