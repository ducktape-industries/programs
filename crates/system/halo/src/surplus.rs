//! A vote and a computer owner's yes end with the last code that asks for them. The programs role
//! keeps the changes in order of the height they were given, not the order they landed in. Follow
//! that record, not the delivery order of the announcements, before accepting any new permission.
//! Subscriptions tells halo of them, and is asked to again at the next op where it could not hear yet: a
//! network may be founded with halo ahead of it.
use ::program::requires::StatedHalo;
use ::program::within::wanted_of;
use ::program::{Error, ExecCtx, Outcome, QueryCtx, code};
use abi::BlobId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use programs_role::{Came, Change, Course, PageRequest, Which, ask};
use std::collections::{BTreeMap, BTreeSet};
use store::{Item, Map, Row};
use subscriber_trait::{Announcement, Subscriber};
use subscriptions_trait::{Hears, Place};

use crate::placements::{self, OPTIONAL, PLACERS_OF, SLOTS, optional, rostered, write_optional};
use crate::tables::{GRANTS, HEARS};
use crate::{Capability, Halo, Op, gave};

const ASKS_FOR_NOTHING: StatedHalo = StatedHalo {
    grants: Vec::new(),
    targets: Vec::new(),
    optional: Vec::new(),
};

/// Everything through this height, and the landings ahead of a change still in preparation.
#[derive(Clone, Default, PartialEq, Eq, BorshDeserialize, BorshSerialize, BorshSchema)]
pub(crate) struct Seen {
    through: u64,
    ahead: BTreeSet<(u64, String)>,
}

pub(crate) const SEEN: Item<Seen> = Item::new("changes-seen");
/// The message that asked to be told of each change, while nothing refused it.
pub(crate) const ASKED: Item<u64> = Item::new("changes-asked");
/// The code of each program that had `Capability::Abroad` or `Capability::Upload` with another power before
/// either had a name. It goes on asking for them until other code runs, which says by name what it wants.
pub(crate) const UNNAMED: Map<String, BlobId> = Map::new("opens-unnamed/");

pub(crate) fn hear(ctx: &ExecCtx) -> Result<(), Error> {
    if ctx.env().role(abi::role::PROGRAMS).is_err() {
        return Ok(());
    }
    if SEEN.get(ctx)?.is_none() {
        let preceding = ctx.env().height.saturating_sub(1);
        let through = closed(ctx, preceding)?.unwrap_or(preceding);
        let mut ahead = BTreeSet::new();
        if through < preceding {
            for course in since(ctx, through)?.courses {
                if course.height <= preceding {
                    ahead.insert((course.height, course.change.program().to_owned()));
                }
            }
        }
        SEEN.put(ctx, &Seen { through, ahead });
    } else {
        catch_up(ctx, std::iter::empty())?;
    }
    listen(ctx);
    Ok(())
}

fn listen(ctx: &ExecCtx) {
    let Some(subscriptions) = subscriptions_trait::seated(ctx) else {
        return;
    };
    let programs = Place::Role {
        role: abi::role::PROGRAMS.into(),
        tail: Vec::new(),
    };
    let asks = subscriptions_trait::Op::Subscribe {
        at: programs,
        hears: Hears::All,
    };
    ASKED.put(ctx, &wanted_of(ctx, subscriptions, &asks).seq);
}

pub(crate) fn answered(ctx: &ExecCtx, message: u64, outcome: &Outcome) -> Result<(), Error> {
    let is_refused = matches!(outcome, Outcome::Rejected(_));
    let could_not_hear = is_refused && ASKED.get(ctx)? == Some(message);
    if could_not_hear {
        ASKED.remove(ctx);
    }
    Ok(())
}

impl Subscriber for Halo {
    fn heard(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
        let Some(sender) = activity.program() else {
            return Ok(());
        };
        let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
        if ctx.same_program(&programs, &sender)? {
            let names = activity
                .addresses
                .iter()
                .filter_map(|address| programs_role::name_at(address));
            catch_up(ctx, names)?;
        }
        Ok(())
    }
}

pub(crate) fn before(ctx: &ExecCtx, op: &Op) -> Result<(), Error> {
    if ASKED.get(ctx)?.is_none() {
        listen(ctx);
    }
    match op {
        Op::Place { program, .. }
        | Op::PlaceWithin { program, .. }
        | Op::PlaceOn { program, .. }
        | Op::PlaceFor { program, .. }
        | Op::Grants { program, .. }
        | Op::ChangeGrants { program, .. }
        | Op::Permit { program, .. }
        | Op::Optional { program, .. }
        | Op::ChangeOptional { program, .. }
        | Op::PlacersOf { program, .. }
        | Op::AllowProgram { program, .. }
        | Op::ApproveCommand { program, .. }
        | Op::ApproveCommandThatReaches { program, .. } => {
            catch_up(ctx, std::iter::once(program).cloned())
        }
        _ => Ok(()),
    }
}

/// The first pending change holds back the frontier. An unknown pending change holds it
/// where it is, without preventing the known landings from taking effect.
fn closed(ctx: &QueryCtx, newest: u64) -> Result<Option<u64>, Error> {
    if newest == 0 {
        return Ok(Some(0));
    }
    let page = PageRequest::first(1);
    let waiting = ask::Changes {
        of: Which::Waiting,
        page: page.clone(),
    };
    let first = match ctx.ask_role(waiting) {
        Ok((_, pending)) => match pending.items.first() {
            Some(open) => match open.read() {
                Some(course) => Some(course.height),
                None => return Ok(None),
            },
            None => None,
        },
        Err(err) if err.code == code::UNSUPPORTED => match ctx.ask_role(ask::Scheduled { page }) {
            Ok(pending) => pending.items.first().map(|change| change.height),
            Err(err) if err.code == code::UNSUPPORTED => return Ok(None),
            Err(err) => return Err(err),
        },
        Err(err) => return Err(err),
    };
    Ok(Some(first.map_or(newest, |height| {
        newest.min(height.saturating_sub(1))
    })))
}

#[derive(Default)]
struct History {
    courses: Vec<Course>,
    incomplete: bool,
}

fn since(ctx: &QueryCtx, through: u64) -> Result<History, Error> {
    let mut history = History::default();
    let mut after = None;
    loop {
        let page = PageRequest { after, limit: None };
        let asked = ask::Changes {
            of: Which::Landed,
            page,
        };
        let (_, landed) = match ctx.ask_role(asked) {
            Err(err) if err.code == code::UNSUPPORTED => {
                history.incomplete = true;
                break;
            }
            answer => answer?,
        };
        for open in landed.items {
            let Some(course) = open.read() else {
                history.incomplete = true;
                continue;
            };
            if course.height <= through {
                return Ok(history);
            }
            history.courses.push(course);
        }
        after = landed.next;
        if after.is_none() {
            break;
        }
    }
    Ok(history)
}

fn catch_up(ctx: &ExecCtx, names: impl Iterator<Item = String>) -> Result<(), Error> {
    if ctx.env().role(abi::role::PROGRAMS).is_err() {
        return Ok(());
    }
    let seen = SEEN.get(ctx)?.unwrap_or_default();
    let history = since(ctx, seen.through)?;
    apply(ctx, seen, history.courses)?;
    if history.incomplete {
        for name in names {
            current(ctx, &name)?;
        }
    }
    Ok(())
}

fn apply(ctx: &ExecCtx, seen: Seen, courses: Vec<Course>) -> Result<(), Error> {
    let Some(newest) = courses.first() else {
        return Ok(());
    };
    let through = closed(ctx, newest.height)?.unwrap_or(seen.through);
    let mut ahead = BTreeSet::new();
    let mut names = BTreeMap::new();
    let mut changes = Vec::new();
    for course in courses {
        let name = course.change.program().to_owned();
        let at = (course.height, name.clone());
        if course.height > through {
            ahead.insert(at.clone());
        }
        if let Change::Rename { from, to } = course.change {
            // Before this rename, changes at the destination belong to another program.
            let now = names.insert(to.clone(), None).unwrap_or(Some(to));
            names.insert(from, now);
        } else if !seen.ahead.contains(&at) {
            let now = names.get(&name).cloned().unwrap_or(Some(name));
            if let Some(now) = now {
                changes.push((now, course));
            }
        }
    }
    let mut gaps = BTreeMap::new();
    for (name, course) in changes.into_iter().rev() {
        landed(ctx, name, course, &mut gaps)?;
    }
    let now = Seen { through, ahead };
    if seen != now {
        SEEN.put(ctx, &now);
    }
    Ok(())
}

/// Programs may have released a version's code by the time we hear of it. Across such a
/// gap in these landings, compare the next readable version with the one before the gap.
fn landed(
    ctx: &ExecCtx,
    name: String,
    course: Course,
    gaps: &mut BTreeMap<String, BlobId>,
) -> Result<(), Error> {
    let entry = match course.change {
        Change::Remove(_) => {
            gaps.remove(&name);
            return placements::uninstalled(ctx, &name);
        }
        Change::Set(entry) | Change::Publish { entry, .. } => entry,
        _ => return Ok(()),
    };
    if !GRANTS.has(ctx, &name) && !OPTIONAL.has(ctx, &name) {
        return Ok(());
    }
    let before = match course.came {
        Came::Landed { before, .. } => gaps.remove(&name).or(before),
        _ => return Ok(()),
    };
    // A later landing may already have replaced this code. Asking by name then
    // would miss a power that disappeared for just one version.
    let running = rostered(ctx, &name)?;
    let declaration = |code| {
        let stated = if running == Some(code) {
            placements::stated_now(ctx, &name, code)
        } else {
            placements::stated_in(ctx, code)
        };
        stated.map(|stated| stated.and_then(|s| s.halo))
    };
    match declaration(entry.code) {
        Ok(Some(asks)) => narrow(ctx, &name, entry.code, asks),
        Ok(None) => {
            // Code predating declarations keeps its grants. Dropping a declaration gives them up.
            if before.is_some_and(|code| matches!(declaration(code), Ok(Some(_)))) {
                UNNAMED.remove(ctx, &name);
                placements::within(ctx, &name, &ASKS_FOR_NOTHING)?;
            }
            Ok(())
        }
        Err(_) => {
            if let Some(code) = before {
                gaps.insert(name, code);
            }
            Ok(())
        }
    }
}

fn asks_now(ctx: &QueryCtx, name: &str, code: BlobId) -> Option<StatedHalo> {
    placements::stated_now(ctx, name, code).ok()??.halo
}

fn narrow(ctx: &ExecCtx, name: &String, code: BlobId, asks: StatedHalo) -> Result<(), Error> {
    let asks = with_unnamed(ctx, name, code, asks)?;
    let is_of_other_code = UNNAMED.get(ctx, name)?.is_some_and(|before| before != code);
    if is_of_other_code {
        UNNAMED.remove(ctx, name);
    }
    placements::within(ctx, name, &asks)
}

fn with_unnamed(
    ctx: &QueryCtx,
    name: &String,
    code: BlobId,
    mut asks: StatedHalo,
) -> Result<StatedHalo, Error> {
    if UNNAMED.get(ctx, name)? == Some(code) {
        let opened = opened_unnamed(&[&asks.grants[..], &asks.optional].concat());
        asks.optional.extend(opened);
    }
    Ok(asks)
}

/// A computer came to read its rows. Each landing until then had to leave in them what its core opened
/// whether the code asked for it or not, and that is measured now, by the code that runs. Code that states
/// nothing keeps what it has, as it does when it lands.
pub(crate) fn reads_its_rows(ctx: &ExecCtx, node: &[u8]) -> Result<(), Error> {
    if !gave::is_noted(ctx)? {
        return Ok(());
    }
    for (_, slot) in SLOTS.scan(ctx, SLOTS.prefix_of(&node.to_vec()))? {
        let Some(code) = rostered(ctx, &slot.program)? else {
            continue;
        };
        let Some(asks) = asks_now(ctx, &slot.program, code) else {
            continue;
        };
        let asks = with_unnamed(ctx, &slot.program, code, asks)?;
        let powers = [&asks.grants[..], &asks.optional].concat();
        gave::no_wider_than_asked(ctx, node, &slot.program, slot.id, &powers)?;
    }
    Ok(())
}

/// What `powers` opened besides, of what they leave out, before it had a name.
fn opened_unnamed(powers: &[Capability]) -> Vec<Capability> {
    let has = |power| powers.contains(&power);
    let opened = [
        (Capability::Abroad, has(Capability::Lane)),
        (
            Capability::Upload,
            has(Capability::Submit) || has(Capability::Process),
        ),
    ];
    let left_out = opened
        .into_iter()
        .filter(|(power, is_open)| *is_open && !has(*power));
    left_out.map(|(power, _)| power).collect()
}

/// Each program from before those names asks for what it had, so that nothing it does stops.
pub(crate) fn asks_by_name(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    size: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let page = GRANTS.batch(ctx, after.as_deref(), size)?;
    for (program, row) in page.rows {
        let Some(code) = rostered(ctx, &program)? else {
            continue;
        };
        let mut beside = optional(ctx, &program)?;
        let opened = opened_unnamed(&[&row.grants[..], &beside].concat());
        if opened.is_empty() {
            continue;
        }
        beside.extend(opened);
        beside.sort();
        write_optional(ctx, &program, &beside);
        UNNAMED.put(ctx, &program, &code);
    }
    Ok(page.next)
}

pub(crate) fn of_earlier_code(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    size: u64,
) -> Result<Option<Vec<u8>>, Error> {
    if ctx.env().role(abi::role::PROGRAMS).is_err() {
        return Ok(None);
    }
    let (table, after) = moves::cursor::<(u8, Option<Vec<u8>>)>(after)?.unwrap_or_default();
    let after = after.as_deref();
    let next = match table {
        0 => older(ctx, GRANTS, after, size)?,
        1 => older(ctx, OPTIONAL, after, size)?,
        2 => older(ctx, PLACERS_OF, after, size)?,
        _ => older(ctx, HEARS, after, size)?,
    };
    let cursor = match next {
        Some(_) => (table, next),
        None if table < 3 => (table + 1, None),
        None => return Ok(None),
    };
    Ok(Some(abi::encode(&cursor)))
}

fn older<V: Row>(
    ctx: &ExecCtx,
    table: Map<String, V>,
    after: Option<&[u8]>,
    size: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let page = table.batch(ctx, after, size)?;
    for (name, _) in page.rows {
        let already_seen = table.prefix() != GRANTS.prefix() && GRANTS.has(ctx, &name);
        if already_seen {
            continue;
        }
        current(ctx, &name)?;
    }
    Ok(page.next)
}

/// At upgrade, or when the history is incomplete, use the installed code for this name.
/// A vote may also be waiting for the first installation of a program.
fn current(ctx: &ExecCtx, name: &String) -> Result<(), Error> {
    if let Some(code) = rostered(ctx, name)? {
        if let Some(asks) = asks_now(ctx, name, code) {
            narrow(ctx, name, code, asks)?;
        }
        return Ok(());
    }
    let asked = ask::Names {
        names: vec![name.clone()],
        at_height: None,
    };
    let rows = match ctx.ask_role(asked) {
        Err(err) if err.code == code::UNSUPPORTED => return Ok(()),
        answer => answer?,
    };
    let Some(row) = rows.first().and_then(|row| row.read()) else {
        return Ok(());
    };
    let installing = row
        .waits
        .iter()
        .any(|wait| matches!(wait.change, Change::Set(_) | Change::Publish { .. }));
    if !installing {
        placements::uninstalled(ctx, name)?;
    }
    Ok(())
}
