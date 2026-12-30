//! The places a resource takes in, as its own program answers (`resource`'s `TakenIn`), asked of
//! each program that ever gave an agent work: a conversation bound to the resource whole hears and
//! posts there, after one bound to the place itself, and a message it hears there and the
//! resource's notice of it reach it once, whichever comes first. A room where people talk is taken in
//! by none, since they talk with one conversation there (`errands.rs`).
use ::program::{Error, ExecCtx, QueryCtx};
use identity_role::AccountNumber;
use messaging_trait::{Address, Message, Resource};
use store::{Map, Set};

use crate::agents::thread;
use crate::errands::Rooms;
use crate::state::BOUND;
use crate::{Place, ThreadRow, place_names};

pub(crate) const GIVERS: Set<String> = Set::new("givers/");
pub(crate) const ONCE: Map<(u64, String, u64), bool> = Map::new("once/");

const TOLD: &str = "covers/";
pub(crate) const COVERS: Map<(String, String), Place> = Map::new(TOLD);
pub(crate) const TOLD_BEFORE: &[&str] = &[COVERS.prefix(), "covered/"];

pub(crate) fn gives(ctx: &ExecCtx, place: &str) {
    if let Some(at) = Place::of_key(place) {
        GIVERS.insert(ctx, &at.resource().program);
    }
}

/// The key of each place that a resource takes in, and that resource's.
pub(crate) type Taken = Vec<(String, String)>;

pub(crate) fn taken_in(ctx: &QueryCtx, places: &[String]) -> Result<Taken, Error> {
    let mut taken = Vec::new();
    let givers = GIVERS.scan(ctx, GIVERS.prefix_of(&()))?;
    if givers.is_empty() || places.is_empty() {
        return Ok(taken);
    }
    let mut asked = Vec::new();
    for place in places.iter().filter_map(|key| Place::of_key(key)) {
        asked.push(place_names::now_at(
            ctx,
            &place.thread_address(place.root()),
        )?);
    }
    let mut rooms = Rooms::default();
    for giver in givers {
        let giver = place_names::program_now(ctx, &giver)?;
        // what one program can't say of its own things keeps no agent from hearing a message
        let its_own = resource_trait::taken_in(ctx, &giver, asked.clone()).unwrap_or_default();
        for (at, resource) in its_own {
            let at = place_names::address(ctx, at)?;
            if rooms.people_talk_in(ctx, &at.resource) {
                continue;
            }
            let root = at.thread();
            let by = Address::of(place_names::resource(ctx, resource)?);
            taken.push((Place::of(at, root).key(), Place::of(by, None).key()));
        }
    }
    Ok(taken)
}

pub(crate) fn covering<'t>(
    ctx: &QueryCtx,
    agent: AccountNumber,
    taken: impl Iterator<Item = &'t (String, String)>,
    key: &str,
) -> Result<Option<ThreadRow>, Error> {
    for (_, by) in taken.filter(|(at, _)| at == key) {
        let Some(bound) = BOUND.get(ctx, &(agent, by.clone()))? else {
            continue;
        };
        let row = thread(ctx, bound.thread)?;
        if !row.closed {
            return Ok(Some(row));
        }
    }
    Ok(None)
}

pub(crate) fn covered_by(ctx: &QueryCtx, wholes: &[Place], keys: &[String]) -> Result<bool, Error> {
    let taken = taken_in(ctx, keys)?;
    let is_whole = |by: &String| wholes.iter().any(|whole| whole.key() == *by);
    Ok(taken.iter().any(|(_, by)| is_whole(by)))
}

pub(crate) fn told_already(
    ctx: &ExecCtx,
    row: &ThreadRow,
    said: &Message,
    covered: bool,
) -> Result<bool, Error> {
    let by_notice = said.notice().is_some();
    let message = match said.notice() {
        Some(notice) => match notice.link.as_deref() {
            Some(link) => covered_message(ctx, row, link)?,
            None => None,
        },
        None if covered => Some((said.at.resource.key(), said.seq)),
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
    let Some(said) = crate::messages::said_at(ctx, row.agent, &resource, seq) else {
        return Ok(None);
    };
    let places = crate::agents::places_of(&crate::timelines::room(&said), said.thread())?;
    let heard = crate::conversations::heard_at(ctx, row.agent, &places)?;
    let heard_here = heard.is_some_and(|(found, _, covered)| covered && found.id == row.id);
    Ok(heard_here.then(|| (resource.key(), seq)))
}

pub(crate) fn message_of(ctx: &QueryCtx, link: &str) -> Result<Option<(Resource, u64)>, Error> {
    let named = crate::messages::named(ctx, link)?;
    Ok(named.and_then(|(at, seq)| Some((at.resource, seq?))))
}

pub(crate) fn released(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    for (key, _) in ONCE.scan(ctx, ONCE.prefix_of(&id))? {
        ONCE.remove(ctx, &key);
    }
    Ok(())
}

/// A page of what programs told harness that their resources cover, before they were asked: what
/// stays of it is which programs did.
pub(crate) fn told_before_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let page = moves::take(ctx, TOLD_BEFORE, after, limit);
    for (_, row) in &page.rows {
        if row.key.starts_with(COVERS.prefix().as_bytes()) {
            let (by, _) = COVERS.key_of(&row.key)?;
            gives(ctx, &by);
        }
    }
    Ok(page.next)
}

pub(crate) fn givers_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let given = crate::given::GIVEN_AT.batch(ctx, after.as_deref(), limit)?;
    for ((place, _), ()) in given.rows {
        gives(ctx, &place);
    }
    Ok(given.next)
}
