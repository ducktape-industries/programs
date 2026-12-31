//! What is kept of a thing outside, under its path: who brought it in, what each source says of it, and
//! each spot that links it. None of it is a feed's, but for the row a look works on, which has a number as
//! any feed's has and is in none of the tables that list feeds.
use ::program::schema::Table;
use ::program::{Error, ExecCtx, ProgramId, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Map, Renamed, Set};
use words::Index;

use super::address::{Known, Not, known};
use crate::state::{FEEDS, FeedId, FeedRow};
use crate::{AccountNumber, OUTSIDE, Path, Said, Shown, Stands, address_of, text};

/// A thing's path, `https:/github.com/acme/shop/issues/7`.
pub(crate) type ThingPath = String;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ThingRow {
    /// The address it was linked by last.
    pub opens: String,
    /// What one of its addresses called it, the last that said a name.
    pub called: Option<String>,
    pub by: AccountNumber,
    pub since: u64,
    /// The row a look at it works on, where its service is read.
    pub look: Option<FeedId>,
    /// When its look comes that was put off last, as its host had been asked enough.
    pub put_off: Option<u64>,
}

/// How often the things at one host were looked at since the hour began, and how many were put off.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Hour {
    pub since: u64,
    pub looks: u64,
    pub put_off: u64,
}

/// A spot by whoever told of it, its place and the parts that lead there: `(teller, place, parts)`.
pub(crate) type Spot = (ProgramId, String, String);

/// By place, and in each the newest last: `(thing, place, when, (teller, parts))`.
pub(crate) type LinkedKey = (ThingPath, String, u64, (ProgramId, String));

pub const THINGS: Map<ThingPath, ThingRow> = Map::new("outside/");
pub const READ: Map<ThingPath, Said> = Map::new("outside-read/");
pub const SAID: Map<ThingPath, Said> = Map::new("outside-said/");
pub const SHOWN: Map<ThingPath, Shown> = Map::new("outside-shown/");
/// The thing people talk at under an id, which is its path's hash: an id holds no slash.
pub const TALKS: Map<String, ThingPath> = Map::new("outside-talk/");

pub const LINKED: Map<LinkedKey, AccountNumber> = Map::new("linked/");
/// Whose links a thing has: who may say what it is called.
pub const LINKERS: Set<(ThingPath, AccountNumber, Spot)> = Set::new("linker/");
/// What each spot links, and since when.
pub const LINKS: Map<Spot, Vec<(ThingPath, u64)>> = Map::new("links/");
/// How far the places of a thing were asked whether they still stand, while that takes several runs.
pub const PLACES_ASKED: Map<ThingPath, String> = Map::new("places-asked/");
pub const HOURS: Map<String, Hour> = Map::new("asked/");
pub const OUTSIDE_WORDS: Set<(String, ThingPath)> = Set::new("outside-word/");
/// The ids of the programs that places and tellers have.
pub const NAMES: Renamed = Renamed::new("outside-ids/");

pub(crate) const FOUND_BY: Index<ThingPath> = Index::new(OUTSIDE_WORDS, &[]);

pub const TABLES: [Table; 12] = [
    THINGS.table(),
    READ.table(),
    SAID.table(),
    SHOWN.table(),
    TALKS.table(),
    LINKED.table(),
    LINKERS.table(),
    LINKS.table(),
    PLACES_ASKED.table(),
    HOURS.table(),
    OUTSIDE_WORDS.table(),
    NAMES.table(),
];

pub(crate) fn is_a_thing(name: &str) -> bool {
    name.strip_prefix(OUTSIDE)
        .is_some_and(|rest| rest.starts_with('/'))
}

pub(crate) fn read(ctx: &QueryCtx, address: &str) -> Result<Known, Not> {
    known(address, |form| ctx.sha256(form))
}

/// The path a thing has now, and what its address says. A service that feeds came to know later may have
/// made one thing of two, and then the link of the second leads to the first. Of a hash nothing is known.
pub(crate) fn settled(ctx: &QueryCtx, path: ThingPath) -> (ThingPath, Option<Known>) {
    let known = address_of(&path).and_then(|address| read(ctx, &address).ok());
    match known {
        Some(known) => (known.path.clone(), Some(known)),
        None => (path, None),
    }
}

/// A thing as somebody named it.
pub(crate) struct Named {
    pub path: ThingPath,
    pub known: Option<Known>,
    /// Whether that was by an address, and not by its thing's link.
    pub is_an_address: bool,
}

/// The thing an address, or a thing's own duck:// link, names. None where that is no thing.
pub(crate) fn named(ctx: &QueryCtx, given: &str) -> Option<Named> {
    let given = given.trim();
    if outside_trait::is_an_address(given) {
        let known = read(ctx, given).ok()?;
        return Some(Named {
            path: known.path.clone(),
            known: Some(known),
            is_an_address: true,
        });
    }
    let (program, tail) = match ducklink::Link::parse(given) {
        Ok(link) if messaging_trait::this_chain(ctx).as_ref() == Some(&link.chain) => {
            (link.program, link.tail)
        }
        Ok(_) => return None,
        Err(_) => ducklink::parts(given)?,
    };
    let is_of_feeds = ctx.same_program(&program, &ctx.env().program);
    if !is_of_feeds.is_ok_and(|is_of_feeds| is_of_feeds) {
        return None;
    }
    let Path::Thing(path) = Path::read(&tail) else {
        return None;
    };
    let (path, known) = settled(ctx, path);
    Some(Named {
        path,
        known,
        is_an_address: false,
    })
}

/// What a source says of a thing, the first that says anything of it.
pub(crate) fn stands(ctx: &QueryCtx, path: &ThingPath) -> Result<Option<Stands>, Error> {
    let said = match READ.get(ctx, path)? {
        Some(read) => Some(read),
        None => SAID.get(ctx, path)?,
    };
    Ok(said.and_then(|said| said.stands))
}

/// What a thing is called: by its service, by an account, by its address, by its page. A page's own title
/// comes that late since many services answer whoever is not logged in with their own name for every file.
pub(crate) fn title(ctx: &QueryCtx, path: &ThingPath) -> Result<String, Error> {
    for said in [READ, SAID] {
        if let Some(said) = said.get(ctx, path)? {
            return Ok(said.title);
        }
    }
    let row = THINGS.get(ctx, path)?;
    let shown = SHOWN.get(ctx, path)?.and_then(|shown| shown.page.read());
    let shown = shown
        .map(|page| page.title)
        .filter(|title| !title.is_empty());
    let called = row.as_ref().and_then(|row| row.called.clone());
    let opens = row.map_or_else(|| path.clone(), |row| row.opens);
    Ok(called.or(shown).unwrap_or_else(|| address_shown(&opens)))
}

const ADDRESS_LETTERS: usize = 100;

/// An address as a person reads it.
pub(crate) fn address_shown(address: &str) -> String {
    let place = address.strip_prefix("https://").unwrap_or(address);
    let place = place.strip_prefix("www.").unwrap_or(place);
    text::cut(place.trim_end_matches('/'), ADDRESS_LETTERS)
}

pub(crate) fn site(ctx: &QueryCtx, opens: &str) -> String {
    read(ctx, opens).map_or_else(|_| address_shown(opens), |known| known.site)
}

/// The words a thing is found by.
pub(crate) fn found_by(ctx: &QueryCtx, path: &ThingPath) -> Result<Option<String>, Error> {
    let Some(row) = THINGS.get(ctx, path)? else {
        return Ok(None);
    };
    let title = title(ctx, path)?;
    Ok(Some(format!("{title}\n{}", site(ctx, &row.opens))))
}

/// Does something to a thing, and keeps the words it is found by in step with it.
pub(crate) fn changing(
    ctx: &ExecCtx,
    path: &ThingPath,
    act: impl FnOnce() -> Result<(), Error>,
) -> Result<(), Error> {
    let was = found_by(ctx, path)?;
    act()?;
    let is = found_by(ctx, path)?;
    FOUND_BY.keep(ctx, path, was.as_deref(), &is.unwrap_or_default());
    Ok(())
}

/// The row a look at a thing works on.
pub(crate) fn looks_at(ctx: &QueryCtx, path: &ThingPath) -> Result<Option<FeedRow>, Error> {
    let look = THINGS.get(ctx, path)?.and_then(|row| row.look);
    match look {
        Some(id) => FEEDS.get(ctx, &id),
        None => Ok(None),
    }
}

pub(crate) fn is_linked(ctx: &QueryCtx, path: &ThingPath) -> Result<bool, Error> {
    let first = LINKED.scan(ctx, LINKED.prefix_of(path).limit(1))?;
    Ok(!first.is_empty())
}
