//! What is told of a thing outside: which spots link it, what its page says of itself, and what an account
//! calls it. A thing is there from the first spot that links it to the last.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, QueryCtx, invalid, not_found, unauthorized, wrong_state};
use abi::open::Open;
use outside_trait::{Address, BlobId, OF_A_SPOT, PICTURE, Page};
use ownership_role::operates;

use super::address::hex;
use super::kept::{
    LINKED, LINKERS, LINKS, LinkedKey, NAMES, Named, PLACES_ASKED, READ, SAID, SHOWN, Spot, TALKS,
    THINGS, ThingPath, ThingRow, changing, is_linked, looks_at, named, site, title,
};
use super::looked;
use crate::state::{FeedId, FeedRow, forget_a_look, keep, numbered};
use crate::telling::{self, Otherwise};
use crate::{AccountNumber, Called, How, Said, Shown, Stands, When, landing, looking, text};

const TITLE_LETTERS: usize = 300;
const ABOUT_LETTERS: usize = 1_000;
const WORD_LETTERS: usize = 100;

/// The minutes between two looks at a thing.
pub(crate) const EVERY: u32 = 240;

fn spot_of(ctx: &QueryCtx, teller: &str, at: &Address) -> Result<Spot, Error> {
    let mut place = at.resource.clone();
    place.program = NAMES.stored(ctx, &place.program)?;
    Ok((NAMES.stored(ctx, teller)?, place.key(), at.anchor_key()))
}

/// Everything a spot links outside now. What is said at a thing itself is no place that links one: it would
/// keep itself alive.
pub(crate) fn links(
    ctx: &ExecCtx,
    at: Address,
    by: AccountNumber,
    links: Vec<String>,
) -> Result<(), Error> {
    let env = ctx.env();
    let teller = env.sending_program()?;
    if ctx.same_program(&at.resource.program, &env.program)? {
        return Ok(());
    }
    at.resource.check()?;
    let spot = spot_of(ctx, &teller, &at)?;
    let mut seen = BTreeSet::new();
    let given = links.iter().filter_map(|link| named(ctx, link));
    let given = given.filter(|one| seen.insert(one.path.clone()));
    let now: Vec<Named> = given.take(OF_A_SPOT).collect();
    let before = LINKS.get(ctx, &spot)?.unwrap_or_default();
    let mut linked = Vec::new();
    for (path, when) in before {
        match now.iter().any(|one| one.path == path) {
            true => linked.push((path, when)),
            false => links_no_more(ctx, &spot, &path, when)?,
        }
    }
    for one in now {
        let is_there = brought(ctx, &one, by)?;
        let is_new = !linked.iter().any(|(path, _)| *path == one.path);
        let is_a_new_link = is_there && is_new;
        if !is_a_new_link {
            continue;
        }
        let when = env.time;
        let path = one.path;
        LINKERS.insert(ctx, &(path.clone(), by, spot.clone()));
        LINKED.put(ctx, &linked_at(&path, &spot, when), &by);
        PLACES_ASKED.remove(ctx, &path);
        looked::wake(ctx, &path)?;
        linked.push((path, when));
    }
    match linked.is_empty() {
        true => LINKS.remove(ctx, &spot),
        false => LINKS.put(ctx, &spot, &linked),
    }
    Ok(())
}

/// Has a thing there for what somebody named, and answers whether there is one: of an address too long for
/// a link nothing is known by the link alone.
fn brought(ctx: &ExecCtx, one: &Named, by: AccountNumber) -> Result<bool, Error> {
    let path = &one.path;
    let before = THINGS.get(ctx, path)?;
    let Some(known) = &one.known else {
        return Ok(before.is_some());
    };
    let says_nothing_new = |row: &ThingRow| !one.is_an_address || row.opens == known.opens;
    let row = match before {
        Some(row) if says_nothing_new(&row) => return Ok(true),
        Some(row) => ThingRow {
            opens: known.opens.clone(),
            called: known.called.clone().or(row.called),
            ..row
        },
        None => {
            let read_at = known.read_at.clone();
            let look = read_at.map(|at| read_from_now_on(ctx, path, at, by));
            TALKS.put(ctx, &talk(ctx, path), path);
            ThingRow {
                opens: known.opens.clone(),
                called: known.called.clone(),
                by,
                since: ctx.env().time,
                look: look.transpose()?,
                put_off: None,
            }
        }
    };
    changing(ctx, path, || {
        THINGS.put(ctx, path, &row);
        Ok(())
    })?;
    Ok(true)
}

pub(crate) fn talk(ctx: &QueryCtx, path: &ThingPath) -> String {
    hex(&ctx.sha256(path.as_str()))
}

fn read_from_now_on(
    ctx: &ExecCtx,
    path: &ThingPath,
    at: String,
    by: AccountNumber,
) -> Result<FeedId, Error> {
    let id = numbered(ctx)?;
    let row = FeedRow {
        id,
        name: path.clone(),
        url: at,
        how: How::Standard,
        every: EVERY,
        by,
        followed: ctx.env().time,
        read: None,
        tag: None,
        looks: 0,
        look: None,
        booked: 0,
        next: None,
        trouble: None,
        overflowed: None,
    };
    keep(ctx, &row)?;
    Ok(id)
}

fn linked_at(path: &ThingPath, spot: &Spot, when: u64) -> LinkedKey {
    let (teller, place, parts) = spot.clone();
    (path.clone(), place, when, (teller, parts))
}

fn links_no_more(ctx: &ExecCtx, spot: &Spot, path: &ThingPath, when: u64) -> Result<(), Error> {
    let at = linked_at(path, spot, when);
    if let Some(by) = LINKED.get(ctx, &at)? {
        LINKERS.remove(ctx, &(path.clone(), by, spot.clone()));
    }
    LINKED.remove(ctx, &at);
    match is_linked(ctx, path)? {
        true => Ok(()),
        false => forgotten(ctx, path),
    }
}

/// Takes a thing away that nothing links any more. What was said at it stays with whoever keeps the
/// conversations, under an id that is the same if somebody links it again.
fn forgotten(ctx: &ExecCtx, path: &ThingPath) -> Result<(), Error> {
    if !THINGS.has(ctx, path) {
        return Ok(());
    }
    let title = title(ctx, path)?;
    if let Some(mut look) = looks_at(ctx, path)? {
        looking::given_up(ctx, &mut look, "nothing links it any more")?;
        forget_a_look(ctx, look.id);
    }
    telling::gone(
        ctx,
        path,
        format!("{title}: nothing here links it any more"),
    )?;
    ctx.blob_release_lines(line(path));
    TALKS.remove(ctx, &talk(ctx, path));
    PLACES_ASKED.remove(ctx, path);
    changing(ctx, path, || {
        THINGS.remove(ctx, path);
        READ.remove(ctx, path);
        SAID.remove(ctx, path);
        SHOWN.remove(ctx, path);
        Ok(())
    })
}

/// The line all the pictures of a thing are held on, and the one of a single picture.
fn line(path: &ThingPath) -> Vec<u8> {
    let mut line = b"outside".to_vec();
    line.extend(abi::encode(path));
    line
}

fn held_on(path: &ThingPath, picture: &BlobId) -> Vec<u8> {
    let mut line = line(path);
    line.extend_from_slice(picture.digest());
    line
}

fn hold(ctx: &ExecCtx, path: &ThingPath, page: &Page) -> Result<(), Error> {
    let picture = |page: &Page| page.picture.as_ref().map(|picture| picture.blob);
    let before = SHOWN.get(ctx, path)?.and_then(|shown| shown.page.read());
    let before = before.as_ref().and_then(picture);
    let now = picture(page);
    if before == now {
        return Ok(());
    }
    if let Some(now) = now {
        ctx.blob_unread(PICTURE);
        ctx.blob_hold_on(now, held_on(path, &now))?;
    }
    if let Some(before) = before {
        ctx.blob_release_lines(held_on(path, &before));
    }
    Ok(())
}

/// The thing an address names, where it is linked.
pub(crate) fn linked(ctx: &QueryCtx, address: &str) -> Result<(ThingPath, ThingRow), Error> {
    let path = named(ctx, address).map(|named| named.path);
    let row = path.as_ref().map(|path| THINGS.get(ctx, path));
    match (path, row.transpose()?.flatten()) {
        (Some(path), Some(row)) => Ok((path, row)),
        _ => Err(not_found(format!(
            "nothing everyone here reads links `{address}`: link it in a room, a task or a page first"
        ))),
    }
}

/// Whether an account links a thing, in a spot that `teller` told of where one is named.
fn links_it(
    ctx: &QueryCtx,
    path: &ThingPath,
    by: AccountNumber,
    teller: Option<&String>,
) -> Result<bool, Error> {
    let of_theirs = LINKERS.scan(ctx, LINKERS.prefix_of(&(path.clone(), by)))?;
    let told_by = |spot: &Spot| teller.is_none_or(|teller| spot.0 == *teller);
    Ok(of_theirs.iter().any(|(_, _, spot)| told_by(spot)))
}

/// Only whoever links a thing says what it is, and the network's owners: its word reaches everybody who
/// links it, and ends what waits there.
fn may_say(ctx: &ExecCtx, path: &ThingPath) -> Result<AccountNumber, Error> {
    let by = ctx.sender_account()?;
    let may = links_it(ctx, path, by, None)? || operates(ctx, by)?;
    if may {
        return Ok(by);
    }
    Err(unauthorized(
        "a thing outside is called something by whoever links it here, or by the network's owners: link it yourself first, in a room, a task or a page",
    ))
}

/// The account a program says something for, which links the thing in what that program told of.
fn said_for(ctx: &ExecCtx, path: &ThingPath, by: AccountNumber) -> Result<AccountNumber, Error> {
    let teller = NAMES.stored(ctx, &ctx.env().sending_program()?)?;
    match links_it(ctx, path, by, Some(&teller))? {
        true => Ok(by),
        false => Err(unauthorized(format!(
            "a program shows a page for an account whose link it told of, and told of none by account {by}"
        ))),
    }
}

/// Keeps what a page says of itself. Many services answer whoever is not logged in with one page of their own
/// for every file: where the address calls the thing something and its page doesn't, the page's words and its
/// picture are left out.
pub(crate) fn shows(
    ctx: &ExecCtx,
    address: &str,
    page: Open<Page>,
    by: Option<AccountNumber>,
) -> Result<(), Error> {
    let (path, row) = linked(ctx, address)?;
    let by = match by {
        Some(by) => said_for(ctx, &path, by)?,
        None => may_say(ctx, &path)?,
    };
    let page = page.read().ok_or_else(|| {
        invalid("the page is of a newer shape than this network reads: send its title, what it is about and its picture")
    })?;
    let title = text::cut(&text::line(&page.title), TITLE_LETTERS);
    let says = title.to_lowercase();
    let called = row.called.map(|called| called.to_lowercase());
    let is_of_the_thing = called.is_none_or(|called| says.contains(&called));
    let about = page.about.filter(|_| is_of_the_thing);
    let about = about.map(|about| text::cut(&text::line(&about), ABOUT_LETTERS));
    let page = Page {
        title,
        about: about.filter(|about| !about.is_empty()),
        picture: page.picture.filter(|_| is_of_the_thing),
    };
    hold(ctx, &path, &page)?;
    let page = Open::from(page);
    let at = ctx.env().time;
    changing(ctx, &path, || {
        SHOWN.put(ctx, &path, &Shown { page, by, at });
        Ok(())
    })
}

pub(crate) fn call(
    ctx: &ExecCtx,
    address: &str,
    title: &str,
    called: Option<Called>,
) -> Result<(), Error> {
    let (path, row) = linked(ctx, address)?;
    let by = may_say(ctx, &path)?;
    if READ.has(ctx, &path) {
        return Err(wrong_state(format!(
            "{} says itself how this stands, and feeds reads it there: look_again has it read now",
            site(ctx, &row.opens)
        )));
    }
    let title = text::cut(&text::line(title), TITLE_LETTERS);
    if title.is_empty() {
        return Err(invalid("title is what the thing is called, one line of it"));
    }
    let now = ctx.env().time;
    let was = SAID.get(ctx, &path)?.and_then(|said| said.stands);
    let is = called.map(|called| Stands {
        state: text::cut(&text::line(&called.state), WORD_LETTERS),
        over: called.over,
        at: called.due.map(|due| When {
            clock: text::cut(&text::line(&due.clock), WORD_LETTERS),
            zone: text::cut(&text::line(&due.zone), WORD_LETTERS),
            ..When::default()
        }),
        moved: None,
    });
    let said = Said {
        title,
        stands: is.map(|is| since_it_moved(was.as_ref(), is, now)),
        by: Some(by),
        at: now,
    };
    let otherwise = otherwise(was.as_ref(), &said);
    changing(ctx, &path, || {
        SAID.put(ctx, &path, &said);
        Ok(())
    })?;
    if let Some(otherwise) = otherwise {
        telling::stands_otherwise(ctx, &path, Some(by), otherwise);
    }
    looked::wake(ctx, &path)
}

/// How a thing stands, with the time it came to.
pub(crate) fn since_it_moved(was: Option<&Stands>, is: Stands, now: u64) -> Stands {
    let as_it_was = was.filter(|was| {
        let is_so = Stands {
            moved: was.moved,
            ..is.clone()
        };
        **was == is_so
    });
    let moved = as_it_was.map_or(Some(now), |was| was.moved);
    Stands { moved, ..is }
}

/// What is told of a thing whose source says something of it: that it stands otherwise than before, or, the
/// first time, that it is over already.
pub(crate) fn otherwise(was: Option<&Stands>, said: &Said) -> Option<Otherwise> {
    let is = said.stands.as_ref()?;
    let words = match was {
        Some(was) => landing::otherwise(was, is),
        None if is.over => vec![looked::over_in_a_word(is).to_owned()],
        None => Vec::new(),
    };
    (!words.is_empty()).then(|| Otherwise {
        said: format!("{}: {}", said.title, words.join(", ")),
        is_over: is.over,
    })
}
