//! What an End takes out of the hierarchy and a BringBack puts back. Each End writes down where it
//! took each entry from, so an entry has the places Ends took from it since somebody last filed it,
//! first to last: it goes back to the first of them that stands, as soon as what that place is under
//! comes back. What comes back is read by whoever read it before: a place kept for someone else is
//! not its place. An address the workspace held nothing of leaves no row as it ends, since a program
//! may end every path it removes, as files does.
use ::program::{Error, ExecCtx, QueryCtx};

use crate::address::{self, Address};
use crate::keep::{keeper, kept};
use crate::levels;
use crate::registered::{moved_rest, of_its_program, register_again, unplaceable};
use crate::rules::{
    entry_holds, holder, last_in_own_kept_folder, position_again, seat, stored_entry,
};
use crate::state::{ENDED, FOLDERS, Holder, REGISTERED, TAKEN, TAKEN_FROM, beneath};
use crate::{Child, Entry, Parent};

type Key = (String, String);

fn key_of(address: &str) -> Result<Key, Error> {
    Ok(address::read(address)?.key())
}

fn places(ctx: &QueryCtx, key: &Key) -> Result<Vec<Entry>, Error> {
    Ok(TAKEN.get(ctx, key)?.unwrap_or_default())
}

fn rewrite(ctx: &ExecCtx, key: &Key, was: &[Entry], now: &[Entry]) -> Result<(), Error> {
    let row = |place: &Entry| {
        let child = Child::Entry(place.address.clone());
        Ok::<_, Error>((holder(&place.parent)?, place.position.clone(), child))
    };
    for place in was {
        TAKEN_FROM.remove(ctx, &row(place)?);
    }
    for place in now {
        TAKEN_FROM.insert(ctx, &row(place)?);
    }
    match now.is_empty() {
        true => TAKEN.remove(ctx, key),
        false => TAKEN.put(ctx, key, &now.to_vec()),
    }
    Ok(())
}

fn note_where_it_sits(ctx: &ExecCtx, key: &Key) -> Result<(), Error> {
    let Some(filed) = stored_entry(ctx, key)? else {
        return Ok(());
    };
    let was = places(ctx, key)?;
    let now: Vec<Entry> = was.iter().cloned().chain([filed]).collect();
    rewrite(ctx, key, &was, &now)
}

fn is_known(ctx: &QueryCtx, key: &Key, it: &Holder) -> Result<bool, Error> {
    let taken_from_it = TAKEN_FROM.scan(ctx, TAKEN_FROM.prefix_of(it).limit(1))?;
    Ok(REGISTERED.has(ctx, key) | TAKEN.has(ctx, key) | !taken_from_it.is_empty())
}

pub(crate) fn note_as_it_ends(
    ctx: &ExecCtx,
    key: &Key,
    address: &str,
    end: &str,
) -> Result<(), Error> {
    if ENDED.has(ctx, key) {
        return Ok(());
    }
    let it = holder(&Parent::Entry(address.to_owned()))?;
    note_where_it_sits(ctx, key)?;
    for (_, _, child) in levels::held(ctx, &it)? {
        if let Child::Entry(held) = child {
            note_where_it_sits(ctx, &key_of(&held)?)?;
        }
    }
    if is_known(ctx, key, &it)? {
        ENDED.put(ctx, key, &end.to_owned());
    }
    Ok(())
}

pub(crate) fn begins_anew(ctx: &ExecCtx, key: &Key) -> Result<(), Error> {
    ENDED.remove(ctx, key);
    rewrite(ctx, key, &places(ctx, key)?, &[])
}

pub(crate) fn placed_anew(ctx: &ExecCtx, address: &str, parent: &Parent) -> Result<(), Error> {
    if let Parent::Entry(above) = parent {
        ENDED.remove(ctx, &key_of(above)?);
    }
    begins_anew(ctx, &key_of(address)?)
}

pub(crate) fn carry_places(
    ctx: &ExecCtx,
    program: &str,
    from: &str,
    to: &str,
) -> Result<(), Error> {
    begins_anew(ctx, &(program.to_owned(), to.to_owned()))?;
    let renamed = |rest: &str| address::spelled(program, &moved_rest(rest, from, to)?);
    carry_places_of(ctx, program, from, renamed)?;
    carry_places_under(ctx, program, from, renamed)
}

fn carry_places_of(
    ctx: &ExecCtx,
    program: &str,
    from: &str,
    renamed: impl Fn(&str) -> Option<String>,
) -> Result<(), Error> {
    let at = (program.to_owned(), from.to_owned());
    let below = (program.to_owned(), format!("{from}/"));
    let mut rows: Vec<_> = (TAKEN.get(ctx, &at)?.into_iter())
        .map(|places| (at.clone(), places))
        .collect();
    rows.extend(TAKEN.scan(ctx, beneath(TAKEN.key(&below)))?);
    for (before, was) in rows {
        if ENDED.has(ctx, &before) {
            continue;
        }
        rewrite(ctx, &before, &was, &[])?;
        let Some(address) = renamed(&before.1) else {
            continue;
        };
        let after = key_of(&address)?;
        begins_anew(ctx, &after)?;
        let named_now = |place| Entry {
            address: address.clone(),
            ..place
        };
        let now: Vec<Entry> = was.into_iter().map(named_now).collect();
        rewrite(ctx, &after, &[], &now)?;
    }
    Ok(())
}

fn carry_places_under(
    ctx: &ExecCtx,
    program: &str,
    from: &str,
    renamed: impl Fn(&str) -> Option<String>,
) -> Result<(), Error> {
    let at = Holder::Entry(program.to_owned(), from.to_owned());
    let below = Holder::Entry(program.to_owned(), format!("{from}/"));
    let mut rows = TAKEN_FROM.scan(ctx, TAKEN_FROM.prefix_of(&at))?;
    rows.extend(TAKEN_FROM.scan(ctx, beneath(TAKEN_FROM.key(&below)))?);
    for (held_by, position, child) in rows {
        let (Holder::Entry(_, rest), Child::Entry(held)) = (held_by, child) else {
            continue;
        };
        if ENDED.has(ctx, &(program.to_owned(), rest.clone())) {
            continue;
        }
        let (Some(before), Some(above)) = (address::spelled(program, &rest), renamed(&rest)) else {
            continue;
        };
        let key = key_of(&held)?;
        let was = places(ctx, &key)?;
        let before = Parent::Entry(before);
        let mut now = was.clone();
        for place in &mut now {
            let is_this_one = (place.parent == before) & (place.position == position);
            if is_this_one {
                place.parent = Parent::Entry(above.clone());
            }
        }
        rewrite(ctx, &key, &was, &now)?;
    }
    Ok(())
}

fn stands(ctx: &QueryCtx, address: &str, parent: &Parent) -> Result<bool, Error> {
    let above = match parent {
        Parent::Top => return Ok(true),
        Parent::Folder(folder) => return Ok(FOLDERS.has(ctx, folder)),
        Parent::Entry(above) => above,
    };
    let is_gone = ENDED.has(ctx, &key_of(above)?) || unplaceable(ctx, above)?.is_some();
    match is_gone {
        true => Ok(false),
        false => Ok(!entry_holds(ctx, address, above)?),
    }
}

pub(crate) fn goes_back_under(
    ctx: &QueryCtx,
    address: &str,
    parent: &Parent,
) -> Result<bool, Error> {
    let is_not_filed_at_all = unplaceable(ctx, address)?.is_some();
    if is_not_filed_at_all {
        return Ok(false);
    }
    if !stands(ctx, address, parent)? {
        return Ok(false);
    }
    let read_by = kept(ctx, &Child::Entry(address.to_owned()))?;
    Ok(read_by == keeper(ctx, parent)?)
}

fn goes_back_to(ctx: &ExecCtx, key: &Key, places: &[Entry], at: usize) -> Result<(), Error> {
    let was = &places[at];
    rewrite(ctx, key, places, &places[..at])?;
    let position = || position_again(ctx, was);
    seat(ctx, &was.address, &was.parent, was.changed, position)
}

fn back_where_it_was(ctx: &ExecCtx, key: &Key, address: &str) -> Result<(), Error> {
    let places = places(ctx, key)?;
    for (at, place) in places.iter().enumerate() {
        if goes_back_under(ctx, address, &place.parent)? {
            return goes_back_to(ctx, key, &places, at);
        }
    }
    match kept(ctx, &Child::Entry(address.to_owned()))? {
        Some(owner) => last_in_own_kept_folder(ctx, owner, address),
        None => Ok(()),
    }
}

fn take_back_what_it_held(ctx: &ExecCtx, address: &str) -> Result<(), Error> {
    let it = Parent::Entry(address.to_owned());
    let held = TAKEN_FROM.prefix_of(&holder(&it)?);
    for (_, _, child) in TAKEN_FROM.scan(ctx, held)? {
        let Child::Entry(held) = child else {
            continue;
        };
        let key = key_of(&held)?;
        if ENDED.has(ctx, &key) {
            continue;
        }
        let places = places(ctx, &key)?;
        let Some(at) = places.iter().position(|place| place.parent == it) else {
            continue;
        };
        if goes_back_under(ctx, &held, &it)? {
            goes_back_to(ctx, &key, &places, at)?;
            continue;
        }
        let mut left = places.clone();
        left.remove(at);
        rewrite(ctx, &key, &places, &left)?;
    }
    Ok(())
}

pub(crate) fn bring_back(ctx: &ExecCtx, address: &str) -> Result<(), Error> {
    let Address { program, rest } = of_its_program(ctx, address)?;
    let key = (program.clone(), rest.clone());
    if REGISTERED.has(ctx, &key) {
        return Ok(());
    }
    let mut back = vec![(key.clone(), address.to_owned())];
    if let Some(end) = ENDED.get(ctx, &key)? {
        let below = (program, format!("{rest}/"));
        let ended_below = ENDED.scan(ctx, beneath(ENDED.key(&below)))?;
        let by_the_same_end = ended_below.into_iter().filter(|(_, by)| *by == end);
        back.extend(by_the_same_end.filter_map(|(key, _)| {
            let address = address::spelled(&key.0, &key.1)?;
            Some((key, address))
        }));
    }
    register_again(ctx, &key, address)?;
    for (key, address) in back {
        ENDED.remove(ctx, &key);
        back_where_it_was(ctx, &key, &address)?;
        take_back_what_it_held(ctx, &address)?;
    }
    Ok(())
}
