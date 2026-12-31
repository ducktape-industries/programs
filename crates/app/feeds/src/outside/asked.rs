//! What is answered of things outside: each one whole or for a card, where it is linked, and what its link is
//! called, stands at and ends with, whether anything links it or not.
use ::program::{Error, QueryCtx, invalid};
use abi::open::Open;
use outside_trait::Tail;
use resource_trait::{Address, What, describe};
use store::ends::WaitEnd;
use store::found::{FoundBy, FoundLink};
use store::standings::{Stage, Standing, Tone};
use words::Budget;

use super::kept::{
    FOUND_BY, LINKED, LinkedKey, NAMES, READ, SAID, SHOWN, THINGS, ThingPath, address_shown,
    found_by, looks_at, named, read, settled, site, stands, title,
};
use super::linking::talk;
use super::looked::{is_left, next_place, over_in_a_word, standing, there_is_none};
use crate::{LinkedAt, PageRequest, PageResponse, Stands, Thing, landing::word, telling};

fn steps(path: &str) -> Vec<String> {
    path.split('/').map(str::to_owned).collect()
}

fn no_link() -> Error {
    invalid("this program has a name no link can hold")
}

pub(crate) fn tail(ctx: &QueryCtx, address: &str) -> Tail {
    match read(ctx, address) {
        Ok(known) => Tail::Is {
            tail: steps(&known.path),
            is_a_hash: known.is_a_hash,
        },
        Err(why) => Tail::Not {
            why: why.to_string(),
        },
    }
}

/// The path of the thing an address or a link names, where something links that.
fn linked_path(ctx: &QueryCtx, address: &str) -> Option<ThingPath> {
    let path = named(ctx, address)?.path;
    THINGS.has(ctx, &path).then_some(path)
}

pub(crate) fn whole(ctx: &QueryCtx, address: &str) -> Result<Option<Thing>, Error> {
    let Some(path) = linked_path(ctx, address) else {
        return Ok(None);
    };
    let Some(row) = THINGS.get(ctx, &path)? else {
        return Ok(None);
    };
    let look = looks_at(ctx, &path)?;
    Ok(Some(Thing {
        link: telling::at(ctx, &path).ok_or_else(no_link)?,
        site: site(ctx, &row.opens),
        title: title(ctx, &path)?,
        stands: stands(ctx, &path)?,
        by: row.by,
        since: row.since,
        talk: talk(ctx, &path),
        read: READ.get(ctx, &path)?,
        called: SAID.get(ctx, &path)?,
        shown: SHOWN.get(ctx, &path)?,
        next: look.as_ref().and_then(|look| look.next),
        trouble: look.and_then(|look| look.trouble),
        opens: row.opens,
    }))
}

pub(crate) fn card(ctx: &QueryCtx, address: &str) -> Result<Option<outside_trait::Thing>, Error> {
    let Some(path) = linked_path(ctx, address) else {
        return Ok(None);
    };
    let Some(row) = THINGS.get(ctx, &path)? else {
        return Ok(None);
    };
    let shown = SHOWN.get(ctx, &path)?;
    let wants_page = shown.is_none() && row.look.is_none();
    let page = shown.and_then(|shown| shown.page.read());
    let (about, picture) = page.map_or((None, None), |page| (page.about, page.picture));
    let stands = stands(ctx, &path)?;
    let look = looks_at(ctx, &path)?;
    Ok(Some(outside_trait::Thing {
        tail: steps(&path),
        site: site(ctx, &row.opens),
        title: title(ctx, &path)?,
        about,
        picture,
        is_left: look.is_some_and(|look| is_left(&look, stands.as_ref())),
        stands: stands.map(for_a_card),
        wants_page,
        by: row.by,
        since: row.since,
        opens: row.opens,
    }))
}

fn for_a_card(stands: Stands) -> outside_trait::Stands {
    let Stands {
        state, over, at, ..
    } = stands;
    let due = at.map(|at| outside_trait::Due {
        clock: at.clock,
        zone: at.zone,
    });
    outside_trait::Stands {
        state: word(&state).to_owned(),
        over,
        due,
    }
}

/// Each place once. A page of them reads through as many as it may hold, and leaves out those that are gone
/// or not everyone's, so it may hold fewer and still go on.
pub(crate) fn linked(
    ctx: &QueryCtx,
    address: &str,
    page: &PageRequest,
) -> Result<PageResponse<Open<LinkedAt>>, Error> {
    let path = named(ctx, address).map(|named| named.path);
    let listing = page.listing(ctx, PageRequest::scope_of(&("linked", &path)))?;
    let Some(path) = path else {
        return Ok(listing.page(Vec::new(), None));
    };
    let after = listing.after().map(<[u8]>::to_vec).map(String::from_utf8);
    let after = after
        .transpose()
        .map_err(|_| invalid("a page cursor of places is a place's key"))?;
    let mut after = after;
    let mut found = Vec::new();
    for _ in 0..listing.limit() {
        let Some(place) = next_place(ctx, &path, after.as_ref())? else {
            return Ok(listing.page(found, None));
        };
        found.extend(linked_at(ctx, &path, &place)?.map(Open::from));
        after = Some(place);
    }
    let goes_on = next_place(ctx, &path, after.as_ref())?.is_some();
    let last = after.filter(|_| goes_on).map(String::into_bytes);
    Ok(listing.page(found, last))
}

fn linked_at(ctx: &QueryCtx, path: &ThingPath, place: &str) -> Result<Option<LinkedAt>, Error> {
    let Some((resource, label)) = standing(ctx, place)? else {
        return Ok(None);
    };
    let of_it = LINKED.prefix_of(&(path.clone(), place.to_owned()));
    let newest = LINKED.scan(ctx, of_it.reverse().limit(1))?.pop();
    let Some(((_, _, when, (teller, parts)), by)): Option<(LinkedKey, _)> = newest else {
        return Ok(None);
    };
    let linked = |program: &str, path: &[String]| {
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        ducklink::path(program, &path)
    };
    let Some(place) = linked(&resource.program, &label.path) else {
        return Ok(None);
    };
    let parts = resource_trait::address::anchor_of(&parts).unwrap_or_default();
    let spot = Address::at(resource, parts);
    let at = match spot.thread() {
        Some(message) => {
            let around = Address::at(spot.resource.clone(), spot.timeline().to_vec());
            let path = messaging_trait::link::path(&around, Some(message));
            linked(&NAMES.now(ctx, &teller)?, &path)
        }
        None => match part_path(ctx, &spot)? {
            Some(path) => linked(&spot.resource.program, &path),
            None => None,
        },
    };
    Ok(Some(LinkedAt {
        at: at.unwrap_or_else(|| place.clone()),
        place,
        title: label.title,
        by,
        when,
    }))
}

/// The rest of the link that opens a part of a place, where its program has one.
fn part_path(ctx: &QueryCtx, spot: &Address) -> Result<Option<Vec<String>>, Error> {
    if spot.anchor.is_empty() {
        return Ok(None);
    }
    let what = What::Object {
        kind: spot.resource.kind.clone(),
        id: spot.resource.id.clone(),
        part: spot.anchor.clone(),
    };
    let described = describe(ctx, &spot.resource.program, what)?.flatten();
    let label = described.and_then(|described| described.label);
    Ok(label
        .map(|label| label.path)
        .filter(|path| !path.is_empty()))
}

/// What a thing is called, also one that nothing links, as far as its address says it.
pub(crate) fn label(ctx: &QueryCtx, path: ThingPath) -> Result<Option<String>, Error> {
    let (path, known) = settled(ctx, path);
    if THINGS.has(ctx, &path) {
        return title(ctx, &path).map(Some);
    }
    Ok(known.map(|known| match known.called {
        Some(called) => called,
        None => address_shown(&known.opens),
    }))
}

pub(crate) fn stage(ctx: &QueryCtx, path: ThingPath) -> Result<Option<Standing>, Error> {
    let path = &settled(ctx, path).0;
    let said_at = |said: Option<crate::Said>| said.map(|said| said.at);
    let said_at = match said_at(READ.get(ctx, path)?) {
        Some(at) => Some(at),
        None => said_at(SAID.get(ctx, path)?),
    };
    Ok(stands(ctx, path)?.map(|stands| stage_of(&stands, said_at.unwrap_or_default())))
}

/// How something of another service stands, in that one's word.
pub(crate) fn stage_of(stands: &Stands, came: u64) -> Standing {
    let stage = match (stands.over, word(&stands.state)) {
        (true, _) => Stage::Over {
            word: over_in_a_word(stands).to_owned(),
            tone: Tone::Good,
        },
        (false, "") => Stage::UnderWay,
        (false, word) => Stage::Unstarted {
            word: word.to_owned(),
        },
    };
    Standing {
        stage,
        since: stands.moved.unwrap_or(came),
    }
}

/// What ends a wait at a thing. One that feeds reads ends whether anything links it yet or not: whoever
/// awaits it links it in the same op, and what it tells of that arrives after this is asked. At a link that
/// leads to another thing by now nothing is told.
pub(crate) fn end(ctx: &QueryCtx, path: ThingPath) -> Result<Option<WaitEnd>, Error> {
    if let Some(stands) = stands(ctx, &path)? {
        return Ok(Some(match stands.over {
            true => WaitEnd::Came {
                text: label(ctx, path)?.unwrap_or_default(),
            },
            false => WaitEnd::Comes,
        }));
    }
    let (is_now, known) = settled(ctx, path.clone());
    let is_read = is_now == path && known.is_some_and(|known| known.read_at.is_some());
    let there_is_none = looks_at(ctx, &path)?.is_some_and(|look| there_is_none(&look));
    Ok((is_read && !there_is_none).then_some(WaitEnd::Comes))
}

pub(crate) fn found(
    ctx: &QueryCtx,
    typed: &str,
    page: &PageRequest,
) -> Result<PageResponse<FoundLink>, Error> {
    let terms = words::search_terms(typed);
    let wanted = words::wanted(&terms).map_err(invalid)?;
    let listing = page.listing(ctx, PageRequest::scope_of(&("links-found", &terms)))?;
    let budget = &mut Budget::of_a_page();
    FOUND_BY.found(ctx, &wanted, &listing, budget, |path| {
        let opens = THINGS
            .get(ctx, path)?
            .map(|row| row.opens)
            .unwrap_or_default();
        let link = FoundLink {
            address: telling::at(ctx, path).ok_or_else(no_link)?,
            name: title(ctx, path)?,
            beside: site(ctx, &opens),
            by: FoundBy::Name,
        };
        Ok((link, found_by(ctx, path)?.unwrap_or_default()))
    })
}
