//! What a program answers, read as a figure: one question, by the schema in the code that runs then, so
//! that a figure goes on for as long as its place is there.
use std::collections::BTreeMap;

use ::program::schema::{self, Types};
use ::program::{Error, QueryCtx, invalid, not_found, section, wrong_state};
use borsh::schema::{Definition as Declared, Fields};
use borsh_json::{Interface, MAX_DEPTH, spoken};
use serde_json::Value;

use crate::place::{Place, Together, amounts, spreads};
use crate::spread::{Buckets, held};
use crate::{Definition, Of, Source, THINGS, Takes, Unit};

const PAGES: [&str; 2] = ["PageResponse<", "PageRows<"];
const LISTS: [&str; 3] = ["Vec<", "BTreeSet<", "BTreeMap<"];
const AROUND: [&str; 3] = ["Option<", "Open<", "Later<"];

/// What was read of one thing, for a mean how many it is of, and where those were told apart by how large
/// they were, how they spread.
pub(crate) struct Amount {
    pub(crate) value: u64,
    pub(crate) per: Option<u64>,
    pub(crate) spread: Option<Buckets>,
}

pub(crate) type Found = BTreeMap<String, Amount>;

pub(crate) struct Answered {
    pub(crate) found: Found,
    pub(crate) is_whole: bool,
}

/// The places a definition reads.
struct Places {
    at: Place,
    thing: Option<Place>,
    per: Option<Place>,
}

impl Places {
    fn of(source: &Source) -> Result<Places, Error> {
        let read = |written: &Option<String>| written.as_deref().map(Place::read).transpose();
        let places = Places {
            at: Place::read(&source.at)?,
            thing: read(&source.thing)?,
            per: read(&source.per)?,
        };
        let others = places.thing.iter().chain(&places.per);
        for other in others {
            if !other.is_beside(&places.at) {
                return Err(invalid(
                    "thing and per go through the same lists as at does: /shops/items/*/name beside /shops/items/*/waiting",
                ));
            }
        }
        Ok(places)
    }

    fn all(&self) -> impl Iterator<Item = &Place> {
        std::iter::once(&self.at)
            .chain(&self.thing)
            .chain(&self.per)
    }
}

fn agreed(definition: &Definition) -> Result<Places, Error> {
    let Definition {
        title,
        unit,
        of,
        takes,
        source,
        ..
    } = definition;
    titled(title)?;
    let has_two = matches!(takes, Takes::Mean | Takes::Spread);
    if has_two != source.per.is_some() {
        return Err(invalid(
            "per is where the second total of a mean stands, or the list of its spread: those two have one, and nothing else does",
        ));
    }
    let is_of_things = *of != Of::Network;
    if is_of_things != source.thing.is_some() {
        return Err(invalid(
            "thing is where each of a list says what it is called: a figure of the network as a whole has none, and any other has one",
        ));
    }
    let is_a_time = *takes == Takes::Since;
    if is_a_time & (*unit != Unit::Microseconds) {
        return Err(invalid("how long ago a time was is told in microseconds"));
    }
    Places::of(source)
}

pub(crate) fn titled(title: &str) -> Result<(), Error> {
    match title.trim().is_empty() {
        true => Err(invalid("a figure has a title, which people read")),
        false => Ok(()),
    }
}

fn interface(ctx: &QueryCtx, program: &str) -> Result<Interface, Error> {
    let Some(code) = ctx.code_of(program)? else {
        return Err(not_found(format!("no program {program} runs here")));
    };
    let carried = section::read(ctx, code, schema::SECTION)?;
    let carried = carried.ok_or_else(|| {
        wrong_state(format!(
            "the code of {program} does not say what it answers"
        ))
    })?;
    Interface::read(&carried)
        .map_err(|why| wrong_state(format!("what the code of {program} says it answers {why}")))
}

fn within<'i>(interface: &'i Interface, declared: &'i str) -> Option<&'i str> {
    let around = (AROUND.iter()).find_map(|around| declared.strip_prefix(around));
    if let Some(held) = around {
        return held.strip_suffix('>');
    }
    match interface.schema.get_definition(declared)? {
        Declared::Struct {
            fields: Fields::UnnamedFields(held),
        } => match held.as_slice() {
            [only] => Some(only),
            _ => None,
        },
        _ => None,
    }
}

fn is_one_of(interface: &Interface, declared: &str, sorts: &[&str]) -> bool {
    let inwards = std::iter::successors(Some(declared), |&declared| within(interface, declared));
    let is_one = |declared: &str| sorts.iter().any(|sort| declared.starts_with(sort));
    inwards.take(MAX_DEPTH).any(is_one)
}

fn is_whole(interface: &Interface, at: &Place, answer: &Value) -> Result<bool, Error> {
    let mut is_whole = true;
    for list in at.lists_on_the_way() {
        let is_one = |place: &Place, sorts: &[&str]| {
            let declared = interface.reply_at(&place.in_a_schema());
            declared.is_ok_and(|declared| is_one_of(interface, &declared, sorts))
        };
        if !is_one(&list, &LISTS) {
            continue;
        }
        let page = list.parent();
        let is_a_page = page.as_ref().is_some_and(|page| is_one(page, &PAGES));
        is_whole &= is_a_page;
        let goes_on = page
            .filter(|_| is_a_page)
            .is_some_and(|page| page.goes_on(answer));
        if goes_on {
            return Err(invalid(format!(
                "the answer goes on past its page, and a figure asks one question: write the page as {{\"limit\": {THINGS}}}, or where there may be more than that, have the program keep the total and read that"
            )));
        }
    }
    Ok(is_whole)
}

pub(crate) fn read(
    ctx: &QueryCtx,
    program: &str,
    definition: &Definition,
) -> Result<Answered, Error> {
    let places = agreed(definition)?;
    let Definition { takes, source, .. } = definition;
    let query: Value = serde_json::from_str(&source.query)
        .map_err(|why| invalid(format!("the query is not JSON: {why}")))?;
    let interface = interface(ctx, program)?;
    let asked = interface
        .encode_query(&spoken(&query))
        .map_err(|why| invalid(format!("the query is none of {program}'s: {why}")))?;
    for place in places.all() {
        interface
            .reply_at(&place.in_a_schema())
            .map_err(|why| invalid(format!("no such place in what {program} answers: {why}")))?;
    }
    let answer = ctx.query_raw(program.to_owned(), asked)?;
    let answer = interface.decode_reply(&answer).map_err(|why| {
        wrong_state(format!(
            "{program} answered what its code does not say: {why}"
        ))
    })?;
    let Places { at, thing, per } = &places;
    if let Some(instead) = at.answered_instead(&answer) {
        return Err(invalid(format!("this query is answered with {instead}")));
    }
    let is_whole = is_whole(&interface, at, &answer)?;
    let together = match takes {
        Takes::Standing | Takes::Growing | Takes::Mean | Takes::Spread => Together::Added,
        Takes::Since => Together::Least,
    };
    let read = |place| amounts(&answer, place, thing.as_ref(), together).map_err(invalid);
    let is_spread = *takes == Takes::Spread;
    let (mut totals, mut lists) = (BTreeMap::new(), BTreeMap::new());
    match per {
        Some(per) if is_spread => lists = spreads(&answer, per, thing.as_ref()).map_err(invalid)?,
        Some(per) => totals = read(per)?,
        None => {}
    }
    let found = read(at)?.into_iter().map(|(thing, value)| {
        let spread = is_spread.then(|| lists.remove(&thing).unwrap_or_default());
        let mut total = || totals.remove(&thing).unwrap_or(0);
        let per = match &spread {
            Some(spread) => Some(held(spread)),
            None => per.as_ref().map(|_| total()),
        };
        (thing, Amount { value, per, spread })
    });
    let found: Found = found.collect();
    if found.len() > THINGS {
        return Err(invalid(format!(
            "that is {} things, and a figure is of {THINGS} at most: name them by something fewer share, or have the program keep a total",
            found.len()
        )));
    }
    Ok(Answered { found, is_whole })
}
