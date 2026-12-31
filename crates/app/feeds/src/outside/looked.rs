//! Looks at a thing outside, which are a feed's but for this: whether one is begun depends on the places
//! that link the thing and on how often its host was asked, and what the page says is kept as the thing's.
use ::program::{Error, ExecCtx, QueryCtx, Range, wrong_state};
use resource_trait::{Label, Readers, Resource, What, access, describe};
use scheduler_role::{again_in_turn, run_apart};

use super::kept::{
    HOURS, Hour, LINKED, NAMES, PLACES_ASKED, READ, SAID, THINGS, ThingPath, changing, looks_at,
    site, stands, title,
};
use super::linking::{linked, otherwise, since_it_moved};
use crate::fetching::Page;
use crate::state::{FeedRow, keep};
use crate::{How, Op, Said, Stands, Why, landing, looking, reading, telling, text};

const HOUR: u64 = 3_600_000;

/// How often the things at one host are looked at in an hour, all of them together. GitHub answers one
/// computer 60 times an hour, and whoever follows a feed there needs some of that.
const LOOKS_AN_HOUR: u64 = 30;

/// How many places are asked in a run whether they still stand.
const PLACES_A_RUN: usize = 20;

const WHY_LETTERS: usize = 500;

/// Has a thing looked at that is not looked at any more, or never was, in a run of its own: whatever that
/// costs undoes nothing of what linked it.
pub(crate) fn wake(ctx: &ExecCtx, path: &ThingPath) -> Result<(), Error> {
    match looks_at(ctx, path)? {
        Some(row) if rests(&row) => now(ctx, row),
        _ => Ok(()),
    }
}

/// Whether no look at a thing is under way or booked.
fn rests(row: &FeedRow) -> bool {
    row.next.is_none() && row.look.is_none()
}

/// Whether nobody looks at a thing any more though it may yet stand otherwise at its service.
pub(crate) fn is_left(row: &FeedRow, stands: Option<&Stands>) -> bool {
    let is_over = stands.is_some_and(|stands| stands.over);
    rests(row) && !is_over && !there_is_none(row)
}

/// Whether the service itself said that it has no such thing.
pub(crate) fn there_is_none(row: &FeedRow) -> bool {
    let trouble = row.trouble.as_ref();
    trouble.is_some_and(|trouble| is_no_such_thing(&trouble.why))
}

fn now(ctx: &ExecCtx, mut row: FeedRow) -> Result<(), Error> {
    let env = ctx.env();
    row.booked += 1;
    row.next = Some(env.time);
    keep(ctx, &row)?;
    let (feed, booked) = (row.id, row.booked);
    let due = abi::encode(&Op::Due { feed, booked });
    run_apart(ctx, env.program.clone(), due);
    Ok(())
}

/// Has a thing looked at now. One whose look was put off keeps its turn, or each time somebody asks for it
/// the others at its host would come later.
pub(crate) fn look_again(ctx: &ExecCtx, address: &str) -> Result<(), Error> {
    ctx.sender_account()?;
    let (path, thing) = linked(ctx, address)?;
    let Some(row) = looks_at(ctx, &path)? else {
        return Err(wrong_state(format!(
            "feeds doesn't read {}, so there is nothing to look at again: call is how whoever links it says what it is called and how it stands",
            site(ctx, &thing.opens)
        )));
    };
    let is_put_off = row.next.is_some() && row.next == thing.put_off;
    match row.look.is_some() || is_put_off {
        true => Ok(()),
        false => now(ctx, row),
    }
}

/// Whether a look that is due may begin. If not, it is booked for later, or goes on in another run, or
/// nobody is left to look for.
pub(crate) fn may_begin(ctx: &ExecCtx, row: &mut FeedRow) -> Result<bool, Error> {
    let path = row.name.clone();
    match places_stand(ctx, &path)? {
        Stand::Yes => {}
        Stand::AskOn(place) => {
            PLACES_ASKED.put(ctx, &path, &place);
            let (feed, booked) = (row.id, row.booked);
            again_in_turn(ctx, &Op::Due { feed, booked });
            return Ok(false);
        }
        Stand::No => {
            PLACES_ASKED.remove(ctx, &path);
            row.next = None;
            let title = title(ctx, &path)?;
            let said = format!("{title}: nothing that everyone here reads links it any more");
            telling::gone(ctx, &path, said)?;
            return Ok(false);
        }
    }
    PLACES_ASKED.remove(ctx, &path);
    match has_its_turn(ctx, &path)? {
        Ok(()) => Ok(true),
        Err(later) => {
            looking::book(ctx, row, later);
            if let Some(mut thing) = THINGS.get(ctx, &path)? {
                thing.put_off = Some(later);
                THINGS.put(ctx, &path, &thing);
            }
            Ok(false)
        }
    }
}

/// Counts a look among those of the hour at the thing's host, or says when it is to come again. Those that
/// were put off come so many an hour, in their order.
fn has_its_turn(ctx: &ExecCtx, path: &str) -> Result<Result<(), u64>, Error> {
    let now = ctx.env().time;
    let host = path.split('/').nth(1).unwrap_or_default().to_owned();
    let hour = HOURS.get(ctx, &host)?;
    let hour = hour.filter(|hour| now < hour.since.saturating_add(HOUR));
    let mut hour = hour.unwrap_or(Hour {
        since: now,
        looks: 0,
        put_off: 0,
    });
    let turn = match hour.looks < LOOKS_AN_HOUR {
        true => {
            hour.looks += 1;
            Ok(())
        }
        false => {
            let hours = 1 + hour.put_off / LOOKS_AN_HOUR;
            hour.put_off += 1;
            Err(hour.since.saturating_add(hours.saturating_mul(HOUR)))
        }
    };
    HOURS.put(ctx, &host, &hour);
    Ok(turn)
}

enum Stand {
    Yes,
    /// None up to this place does, and there are more.
    AskOn(String),
    No,
}

/// Whether any place that links a thing is still there for everyone to read. Each place's own program says
/// so as it is asked, so none has to tell that a place went.
fn places_stand(ctx: &QueryCtx, path: &ThingPath) -> Result<Stand, Error> {
    let mut after = PLACES_ASKED.get(ctx, path)?;
    for _ in 0..PLACES_A_RUN {
        let Some(place) = next_place(ctx, path, after.as_ref())? else {
            return Ok(Stand::No);
        };
        if standing(ctx, &place)?.is_some() {
            return Ok(Stand::Yes);
        }
        after = Some(place);
    }
    Ok(after.map_or(Stand::No, Stand::AskOn))
}

/// The place that links a thing after another, by their keys.
pub(crate) fn next_place(
    ctx: &QueryCtx,
    path: &ThingPath,
    after: Option<&String>,
) -> Result<Option<String>, Error> {
    let all = LINKED.prefix_of(path);
    let left = match after {
        Some(place) => {
            let of_it = LINKED.prefix_of(&(path.clone(), place.clone()));
            Range::new(of_it.end.unwrap_or_default(), all.end)
        }
        None => all,
    };
    let first = LINKED.scan(ctx, left.limit(1))?.pop();
    Ok(first.map(|((_, place, ..), _)| place))
}

/// What a place that stands and is everyone's to read is, by its key.
pub(crate) fn standing(ctx: &QueryCtx, place: &str) -> Result<Option<(Resource, Label)>, Error> {
    let Some(mut resource) = Resource::of_key(place) else {
        return Ok(None);
    };
    resource.program = NAMES.now(ctx, &resource.program)?;
    let access = access(ctx, &resource)?;
    let is_everyones = access.is_some_and(|access| access.readers == Readers::Anyone);
    if !is_everyones {
        return Ok(None);
    }
    let what = What::Object {
        kind: resource.kind.clone(),
        id: resource.id.clone(),
        part: Vec::new(),
    };
    let described = describe(ctx, &resource.program, what)?.flatten();
    let label = described.and_then(|described| described.label);
    Ok(label.map(|label| (resource, label)))
}

/// Keeps what a thing's service says of it, or says why there is nothing to read in its answer.
pub(crate) fn landed(
    ctx: &ExecCtx,
    row: &mut FeedRow,
    how: &How,
    page: Option<Page>,
) -> Result<Result<String, Why>, Error> {
    let path = row.name.clone();
    let Some(page) = page else {
        if let Some(read) = READ.get(ctx, &path)? {
            let at = ctx.env().time;
            let read = Said { at, ..read };
            READ.put(ctx, &path, &read);
            no_more_once_over(row, &read);
        }
        return Ok(Ok(String::new()));
    };
    let no_feed = |said: &str| Why::NoFeed {
        said: text::cut(said, WHY_LETTERS),
    };
    let item = match reading::read(how, &page.text) {
        Ok(mut read) => read.items.pop(),
        Err(said) => return Ok(Err(no_feed(&said))),
    };
    let Some(item) = item else {
        return Ok(Err(no_feed("it says nothing of the thing")));
    };
    row.tag = page.tag;
    let now = ctx.env().time;
    let was = stands(ctx, &path)?;
    let is = item.stands.map(|stands| Stands {
        state: landing::word(&stands.state).to_owned(),
        ..stands
    });
    let said = Said {
        title: item.title,
        stands: is.map(|is| since_it_moved(was.as_ref(), is, now)),
        by: None,
        at: now,
    };
    no_more_once_over(row, &said);
    let otherwise = otherwise(was.as_ref(), &said);
    changing(ctx, &path, || {
        READ.put(ctx, &path, &said);
        SAID.remove(ctx, &path);
        Ok(())
    })?;
    if let Some(otherwise) = otherwise {
        telling::stands_otherwise(ctx, &path, None, otherwise);
    }
    Ok(Ok(said.title))
}

fn no_more_once_over(row: &mut FeedRow, said: &Said) {
    if said.stands.as_ref().is_some_and(|stands| stands.over) {
        row.next = None;
    }
}

/// Goes on after a look that came to nothing. Only what the service itself says of the thing, that there is
/// none or none it shows to all, ends what waits there; whatever else was in the way may be gone at the
/// next look, which is booked.
pub(crate) fn not_read(ctx: &ExecCtx, row: &mut FeedRow, why: &Why) -> Result<(), Error> {
    if !is_no_such_thing(why) {
        return Ok(());
    }
    (row.next, row.tag) = (None, None);
    let path = row.name.clone();
    changing(ctx, &path, || {
        READ.remove(ctx, &path);
        Ok(())
    })?;
    let is_called_something = SAID.has(ctx, &path);
    if is_called_something {
        return Ok(());
    }
    let opens = THINGS.get(ctx, &path)?.map(|thing| thing.opens);
    let opens = opens.unwrap_or_default();
    let said = format!(
        "{}: {} has no such thing, or none that is open to all",
        title(ctx, &path)?,
        site(ctx, &opens)
    );
    telling::gone(ctx, &path, said)
}

fn is_no_such_thing(why: &Why) -> bool {
    matches!(why, Why::Status { status: 404 | 410 })
}

/// How a thing that is over stands, in its source's word where it has one.
pub(crate) fn over_in_a_word(stands: &Stands) -> &str {
    match landing::word(&stands.state) {
        "" => "done",
        word => word,
    }
}
