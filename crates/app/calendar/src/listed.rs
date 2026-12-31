//! What other programs keep with a date. Every program that says it speaks the trait `dated` is asked for its
//! lists and what stands between two days, and nothing here knows any of them: a rule it keeps is read as an
//! event's is, and one that can't be read leaves the thing on its first day, with what it was.
use ::program::crosspond::{SECTION, Spoken, versions_in};
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, invalid};
use abi::open::{Later, Open};
use dated_trait::{Dated, Query};
use identity_role::ReadingAccount as _;
use pasted_trait::Taken;
use programs_role::{CarriedSections, Section, ask};
use recurring::{Clock, Date, Series, Zone, days_from};

use crate::days::midnight;
use crate::state::{SHOWN, ShownRow};
use crate::times::moment;
use crate::{AT_ONCE, Brought, List, Listed, PageRequest, PageRows, Stamp, Takes};

/// As many pages of one list as one question reads for a fortnight.
const PAGES: usize = 5;
const A_PAGE: u64 = 200;

/// A list by its address: the program that keeps it, and its path there.
fn read(list: &str) -> Result<(String, Vec<String>), Error> {
    ducklink::parts(list).ok_or_else(|| {
        invalid(format!(
            "{list:?} is no list's address: lists answers them, such as @ducktape-industries/feeds/12"
        ))
    })
}

fn address(program: &str, path: &[String]) -> Option<String> {
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    ducklink::path(program, &path)
}

/// One time of a thing of a list, on the clock of the zone that was asked for.
fn one(
    list: &str,
    program: &str,
    thing: &Dated,
    starts: Clock,
    ends: Clock,
    of: &Series,
    zone: &Zone,
) -> Option<Listed> {
    let (from, to) = match (starts, ends) {
        (Clock::Day(first), Clock::Day(last)) => {
            (midnight(zone, first), midnight(zone, days_from(last, 1)))
        }
        (starts, ends) => (
            of.zone().moment(starts.from()),
            of.zone().moment(ends.from()),
        ),
    };
    let at = |clock: Clock, at: i64| match clock {
        Clock::Day(_) => clock.to_string(),
        Clock::At(_) => Clock::At(zone.clock(at)).to_string(),
    };
    Some(Listed {
        list: list.to_owned(),
        address: address(program, &thing.path)?,
        title: thing.title.clone(),
        starts: at(starts, from),
        ends: at(ends, to),
        from: moment(from),
        to: moment(to.max(from)),
        is_whole_days: matches!(starts, Clock::Day(_)),
        moves: thing.moves,
        unread: None,
        whose: thing.whose.clone(),
        due: thing.due.clone(),
    })
}

/// The times of a thing that may touch these days. One whose rule isn't read stands on its first.
fn times(
    list: &str,
    program: &str,
    thing: &Dated,
    (first, last): (Date, Date),
    zone: &Zone,
) -> Vec<Listed> {
    let ends = thing.ends.as_deref().unwrap_or_default();
    let of = thing.zone.as_deref().unwrap_or("UTC");
    let repeats = thing.repeats.as_deref().unwrap_or_default();
    let read = |of: &str, repeats: &str| Series::read(&thing.starts, ends, of, repeats);
    let (series, unread) = match read(of, repeats) {
        Ok(series) => (Ok(series), None),
        // a zone nobody here knows leaves its clock standing as UTC's, which is said too
        Err(why) => {
            let once = read(of, "").or_else(|_| read("UTC", ""));
            (once, Some(why.to_string()))
        }
    };
    let Ok(series) = series else {
        return Vec::new();
    };
    let left_out: Vec<Clock> = thing
        .left_out
        .iter()
        .filter_map(|at| Clock::read(at).ok())
        .collect();
    let is_left_out = |starts: Clock| {
        left_out
            .iter()
            .any(|out| *out == starts || *out == Clock::Day(starts.day()))
    };
    let (from, to) = (
        midnight(zone, days_from(first, -2)),
        midnight(zone, days_from(last, 2)),
    );
    let spans = series.since(from).map(|(_, span)| span);
    let spans = spans.take_while(|span| span.from < to);
    let there = spans.filter(|span| !is_left_out(span.starts));
    let there = there.filter_map(|span| {
        let one = one(list, program, thing, span.starts, span.ends, &series, zone)?;
        Some(Listed {
            unread: unread.clone(),
            ..one
        })
    });
    there.collect()
}

/// Which days are asked for, of whom, and for whom they are read.
pub(crate) struct Wanted<'a> {
    pub days: (Date, Date),
    pub of: &'a [AccountNumber],
    pub zone: &'a Zone,
    pub reader: Option<AccountNumber>,
}

/// The things of a list that may touch these days, and why some of them aren't among these, where that is so.
pub(crate) fn between(
    ctx: &QueryCtx,
    list: &str,
    wanted: &Wanted<'_>,
) -> (Vec<Listed>, Option<String>) {
    let (program, path) = match read(list) {
        Ok(read) => read,
        Err(why) => return (Vec::new(), Some(why.message)),
    };
    let (first, last) = wanted.days;
    let mut found = Vec::new();
    let mut after = None;
    for _ in 0..PAGES {
        let asked = Query::Between {
            list: path.clone(),
            days: dated_trait::Days {
                from: days_from(first, -1).to_string(),
                to: days_from(last, 1).to_string(),
            },
            of: wanted.of.to_vec(),
            reader: wanted.reader,
            page: PageRequest::resume(after, A_PAGE),
        };
        let page = match dated_trait::between(ctx, &program, &asked) {
            Ok(page) => page,
            Err(why) => return (found, Some(why.message)),
        };
        for thing in page.items.iter().filter_map(Open::read) {
            found.extend(times(list, &program, &thing, wanted.days, wanted.zone));
        }
        after = page.next;
        if after.is_none() {
            return (found, None);
        }
    }
    let read = PAGES as u64 * A_PAGE;
    let why =
        format!("it has more than {read} things within two weeks, and the others aren't here");
    (found, Some(why))
}

fn speaks(one: &CarriedSections, of: &str) -> bool {
    let Some(Section::Read(said)) = one.sections.first() else {
        return false;
    };
    let spoken = abi::decode::<Spoken>(said);
    spoken.is_ok_and(|spoken| !versions_in(spoken, of).is_empty())
}

/// The programs that say they speak a trait.
fn speakers(ctx: &QueryCtx, of: &str) -> Result<Vec<String>, Error> {
    let mut speakers = Vec::new();
    let mut after = None;
    loop {
        let carried = ctx.ask_role(ask::Carries {
            programs: Vec::new(),
            sections: vec![SECTION.to_owned()],
            page: PageRequest::resume(after, A_PAGE),
        })?;
        let speak = carried.items.into_iter().filter(|one| speaks(one, of));
        speakers.extend(speak.map(|one| one.program.to_string()));
        after = carried.next;
        if after.is_none() {
            break;
        }
    }
    speakers.retain(|program| *program != ctx.env().program.as_str());
    Ok(speakers)
}

fn kept(ctx: &QueryCtx, address: &str) -> Result<ShownRow, Error> {
    Ok(SHOWN.get(ctx, &address.to_owned())?.unwrap_or_default())
}

/// The lists one program has, as many as are read at once, and why it answers no more of them.
fn kept_by(
    ctx: &QueryCtx,
    program: &str,
    reader: Option<AccountNumber>,
) -> Result<(Vec<List>, Option<String>), Error> {
    let mut lists: Vec<List> = Vec::new();
    let mut after = None;
    loop {
        let page = PageRequest::resume(after, A_PAGE);
        let said = match dated_trait::lists_of(ctx, &program.to_owned(), reader, page) {
            Ok(said) => said,
            Err(why) => return Ok((lists, Some(why.message))),
        };
        for list in said.items.iter().filter_map(Open::read) {
            let Some(address) = address(program, &list.path) else {
                continue;
            };
            let row = kept(ctx, &address)?;
            lists.push(List {
                address,
                name: list.name,
                is_somebodys: list.is_somebodys,
                shown: row.shown,
                hidden: row.hidden,
                silent: Later(None),
            });
        }
        after = said.next;
        if after.is_none() || lists.len() >= AT_ONCE * 2 {
            return Ok((lists, None));
        }
    }
}

/// What each program that takes pasted addresses makes of these words. One that doesn't answer now makes
/// nothing of them.
pub(crate) fn pasted(
    ctx: &QueryCtx,
    words: &str,
    reader: AccountNumber,
) -> Result<Vec<Open<Takes>>, Error> {
    let mut takes = Vec::new();
    let itself = ctx.reading()?.account();
    for program in speakers(ctx, pasted_trait::NAME)? {
        let Ok(taken) = pasted_trait::takes(ctx, &program, words, reader) else {
            continue;
        };
        takes.push(match taken {
            Taken::No => continue,
            Taken::Not(why) => Takes::Not { program, why },
            Taken::ByOp(op) => Takes::ByOp { program, op },
            Taken::Here {
                path,
                silent,
                lets_go,
            } => {
                let its = address(&program, &path);
                let (lists, _) = kept_by(ctx, &program, itself)?;
                let mut lists = lists.into_iter();
                let list = lists.find(|list| Some(&list.address) == its.as_ref());
                Takes::Here(Brought {
                    program,
                    list: list.map(Open::from),
                    silent,
                    lets_go,
                })
            }
        });
    }
    Ok(takes.into_iter().map(Open::from).collect())
}

/// The lists of every program that has any, those that were put on the calendar whether or not their
/// program answers now.
pub(crate) fn lists(ctx: &QueryCtx, page: &PageRequest) -> Result<PageRows<Open<List>>, Error> {
    let mut lists: Vec<List> = Vec::new();
    let mut silent: Vec<(String, String)> = Vec::new();
    let reader = ctx.reading()?.account();
    for program in speakers(ctx, dated_trait::NAME)? {
        let (its, why) = kept_by(ctx, &program, reader)?;
        lists.extend(its);
        silent.extend(why.map(|why| (program, why)));
    }
    for (address, row) in SHOWN.all(ctx)? {
        let is_told = lists.iter().any(|list| list.address == address);
        if row.shown.is_none() || is_told {
            continue;
        }
        let program = ducklink::program_of(&address).unwrap_or_default();
        let why = silent.iter().find(|(silent, _)| *silent == program);
        let why = why.map_or("it is there no more", |(_, why)| why.as_str());
        lists.push(List {
            name: address.clone(),
            address,
            is_somebodys: false,
            shown: row.shown,
            hidden: row.hidden,
            silent: Later(Some(why.to_owned())),
        });
    }
    lists.sort_by(|one, other| (&one.name, &one.address).cmp(&(&other.name, &other.address)));
    let scope = PageRequest::scope_of(&"lists");
    let page = page.listing(ctx, scope)?.slice(&lists)?;
    Ok(page.map(Open::from).into())
}

fn stamp(ctx: &ExecCtx, by: AccountNumber) -> Stamp {
    Stamp {
        by,
        at: ctx.env().time,
    }
}

pub(crate) fn show(ctx: &ExecCtx, by: AccountNumber, list: &str) -> Result<(), Error> {
    let (program, path) = read(list)?;
    let address = address(&program, &path).unwrap_or_else(|| list.to_owned());
    if !speakers(ctx, dated_trait::NAME)?.contains(&program) {
        return Err(invalid(format!(
            "{program} keeps nothing with a date that a calendar could show: lists answers what there is"
        )));
    }
    let row = ShownRow {
        shown: Some(stamp(ctx, by)),
        hidden: None,
    };
    SHOWN.put(ctx, &address, &row);
    Ok(())
}

pub(crate) fn hide(ctx: &ExecCtx, by: AccountNumber, list: &str) -> Result<(), Error> {
    let (program, path) = read(list)?;
    let address = address(&program, &path).unwrap_or_else(|| list.to_owned());
    let row = ShownRow {
        shown: None,
        hidden: Some(stamp(ctx, by)),
    };
    SHOWN.put(ctx, &address, &row);
    Ok(())
}
