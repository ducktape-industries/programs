//! What each op checks and writes and each query answers: any account places folders and entries
//! in one order among their siblings, within a kept folder its owner alone (keep.rs); a folder
//! holding a folder is not deleted, and a deleted folder's entries answer Ungrouped.
use ::program::{
    AccountNumber, Error, ExecCtx, QueryCtx, Range, invalid, not_found, stale, unauthorized,
    wrong_state,
};

use crate::address::{self, Address};
use crate::brought_back::placed_anew;
use crate::finding;
use crate::keep::{self, Reader, begins_again, keeper, kept, taking_out, tell, writes_in};
use crate::levels;
use crate::names::shown;
use crate::order::between;
use crate::over::is_over;
use crate::part_of::under_the_thing;
use crate::registered::{moved_rest, settle_ungrouped, unplaceable};
use crate::state::{
    ENDED_KEPT, ENTRIES, FOLDERS, Holder, KEPT_BY, KEPT_FOLDERS, LEVELS, NAMED, NEXT, ORDER,
    UNGROUPED, beneath,
};
use crate::{
    Child, Entry, Filing, Folder, FolderId, PageRequest, PageResponse, Parent, Placed, Shown, Sits,
    Spot, Stamp, Step,
};

fn writer(ctx: &ExecCtx) -> Result<AccountNumber, Error> {
    of_this_network(ctx.sender_account()?)
}

fn of_this_network(account: AccountNumber) -> Result<AccountNumber, Error> {
    let of_a_linked_network = account & abi::FOREIGN != 0;
    if of_a_linked_network {
        return Err(unauthorized(
            "the workspace is this network's own: an account of a linked network does not change it",
        ));
    }
    Ok(account)
}

fn stamp(ctx: &ExecCtx, by: AccountNumber) -> Stamp {
    Stamp {
        by,
        height: ctx.env().height,
    }
}

fn names_a_resource(ctx: &QueryCtx, name: &str) -> Result<bool, Error> {
    if name.starts_with("duck://") {
        return Ok(true);
    }
    if !name.contains('/') {
        return Ok(false);
    }
    let Some((program, _)) = ducklink::parts(name) else {
        return Ok(false);
    };
    Ok(ctx.code_of(&program)?.is_some())
}

fn named(ctx: &QueryCtx, name: &str) -> Result<String, Error> {
    let name = name.trim();
    if name.is_empty() {
        return Err(invalid("a folder's name is not blank"));
    }
    if names_a_resource(ctx, name)? {
        return Err(invalid(
            r#"Choose a folder name, not a link or address. To file under a page or room, use file with "parent": {"entry": "<address>"}, without duck:// and the network."#,
        ));
    }
    Ok(name.to_owned())
}

fn standing_folder(ctx: &QueryCtx, folder: FolderId) -> Result<Option<Folder>, Error> {
    let row = FOLDERS.get(ctx, &folder)?;
    row.map(|row| as_it_stands(ctx, row)).transpose()
}

fn stored_folder(ctx: &QueryCtx, folder: FolderId) -> Result<Folder, Error> {
    match standing_folder(ctx, folder)? {
        Some(row) => Ok(row),
        None => Err(gone(ctx, folder)?),
    }
}

fn was_made(ctx: &QueryCtx, folder: FolderId) -> Result<bool, Error> {
    let next = NEXT.get(ctx)?.unwrap_or(1);
    Ok((1..next).contains(&folder))
}

fn gone(ctx: &QueryCtx, folder: FolderId) -> Result<Error, Error> {
    Ok(not_found(match was_made(ctx, folder)? {
        true => format!("workspace folder {folder} was deleted"),
        false => format!("there is no workspace folder {folder}"),
    }))
}

fn as_it_stands(ctx: &QueryCtx, row: Folder) -> Result<Folder, Error> {
    let held_by = holder(&under(row.parent))?;
    let position = levels::standing(ctx, held_by, row.position, Child::Folder(row.id));
    Ok(Folder { position, ..row })
}

pub(crate) fn stored_entry(ctx: &QueryCtx, key: &(String, String)) -> Result<Option<Entry>, Error> {
    let row = ENTRIES.get(ctx, key)?;
    row.map(|row| filed_as_it_stands(ctx, row)).transpose()
}

fn filed_as_it_stands(ctx: &QueryCtx, row: Entry) -> Result<Entry, Error> {
    let held_by = holder(&row.parent)?;
    let child = Child::Entry(row.address.clone());
    let position = levels::standing(ctx, held_by, row.position, child);
    Ok(Entry { position, ..row })
}

pub(crate) fn under(parent: Option<FolderId>) -> Parent {
    match parent {
        Some(folder) => Parent::Folder(folder),
        None => Parent::Top,
    }
}

pub(crate) fn holder(parent: &Parent) -> Result<Holder, Error> {
    Ok(match parent {
        Parent::Top => Holder::Top,
        Parent::Folder(folder) => Holder::Folder(*folder),
        Parent::Entry(address) => {
            let Address { program, rest } = address::read(address)?;
            Holder::Entry(program, rest)
        }
    })
}

fn sits_at(ctx: &QueryCtx, child: &Child) -> Result<Option<(Parent, Vec<u8>)>, Error> {
    Ok(match child {
        Child::Folder(folder) => {
            standing_folder(ctx, *folder)?.map(|row| (under(row.parent), row.position))
        }
        Child::Entry(address) => {
            stored_entry(ctx, &address::read(address)?.key())?.map(|row| (row.parent, row.position))
        }
    })
}

pub(crate) fn said_from(ctx: &QueryCtx, parent: &Parent, child: &Child) -> Result<String, Error> {
    let folder = match child {
        Child::Folder(folder) => *folder,
        Child::Entry(address) => return shown(ctx, address.clone()),
    };
    let kept_for = kept(ctx, child)?;
    let is_read_there = kept_for.is_none() || kept_for == keeper(ctx, parent)?;
    Ok(match standing_folder(ctx, folder)? {
        Some(row) if is_read_there => format!("\"{}\"", row.name),
        _ => format!("workspace folder {folder}"),
    })
}

fn first_key(ctx: &QueryCtx, held_by: &Holder, range: Range) -> Result<Option<Vec<u8>>, Error> {
    let rows = levels::scan(ctx, range.limit(1), LEVELS.prefix_of(held_by))?;
    Ok(rows.into_iter().next().map(|(_, position, _)| position))
}

fn sibling_here(ctx: &QueryCtx, parent: &Parent, sibling: &Child) -> Result<Vec<u8>, Error> {
    match sits_at(ctx, sibling)? {
        Some((at, position)) if at == *parent => Ok(position),
        _ => {
            let sibling = said_from(ctx, parent, sibling)?;
            Err(stale(format!(
                "{sibling} does not sit there now, so nothing goes next to it"
            )))
        }
    }
}

fn spot_stands(ctx: &QueryCtx, parent: &Parent, spot: &Spot) -> Result<(), Error> {
    match spot {
        Spot::First | Spot::Last => Ok(()),
        Spot::After(sibling) | Spot::Before(sibling) => {
            sibling_here(ctx, parent, sibling).map(drop)
        }
    }
}

pub(crate) fn position(ctx: &QueryCtx, parent: &Parent, spot: &Spot) -> Result<Vec<u8>, Error> {
    let held_by = holder(parent)?;
    let siblings = ORDER.prefix_of(&held_by);
    match spot {
        Spot::First => {
            let first = first_key(ctx, &held_by, siblings)?;
            Ok(between(&[], first.as_deref()))
        }
        Spot::Last => {
            let last = first_key(ctx, &held_by, siblings.reverse())?;
            Ok(between(last.as_deref().unwrap_or(&[]), None))
        }
        Spot::After(sibling) => {
            let sibling_position = sibling_here(ctx, parent, sibling)?;
            let mut after_sibling =
                ORDER.key(&(held_by.clone(), sibling_position.clone(), sibling.clone()));
            after_sibling.push(0);
            let after_it = Range::new(after_sibling, siblings.end.clone());
            let next = first_key(ctx, &held_by, after_it)?;
            Ok(between(&sibling_position, next.as_deref()))
        }
        Spot::Before(sibling) => {
            let sibling_position = sibling_here(ctx, parent, sibling)?;
            let at_sibling =
                ORDER.key(&(held_by.clone(), sibling_position.clone(), sibling.clone()));
            let before_sibling = Range::new(siblings.start.clone(), Some(at_sibling));
            let previous = first_key(ctx, &held_by, before_sibling.reverse())?;
            Ok(between(
                previous.as_deref().unwrap_or(&[]),
                Some(&sibling_position),
            ))
        }
    }
}

pub(crate) fn position_again(ctx: &QueryCtx, was: &Entry) -> Result<Vec<u8>, Error> {
    let held_by = holder(&was.parent)?;
    let at_it = ORDER.prefix_of(&(held_by.clone(), was.position.clone()));
    let is_taken = first_key(ctx, &held_by, at_it.clone())?.is_some();
    if !is_taken {
        return Ok(was.position.clone());
    }
    let past_it = Range {
        start: at_it.end.unwrap_or_default(),
        ..ORDER.prefix_of(&held_by)
    };
    let next = first_key(ctx, &held_by, past_it)?;
    Ok(between(&was.position, next.as_deref()))
}

fn place(ctx: &ExecCtx, parent: &Parent, spot: &Spot, child: &Child) -> Result<Vec<u8>, Error> {
    let position = position(ctx, parent, spot)?;
    levels::insert(ctx, &(holder(parent)?, position.clone(), child.clone()))?;
    Ok(position)
}

fn lift(ctx: &ExecCtx, parent: &Parent, position: &[u8], child: &Child) -> Result<(), Error> {
    levels::remove(ctx, &(holder(parent)?, position.to_vec(), child.clone()));
    Ok(())
}

fn folder_holds(ctx: &QueryCtx, folder: FolderId, inside: Option<FolderId>) -> Result<bool, Error> {
    let mut at = inside;
    while let Some(id) = at {
        if id == folder {
            return Ok(true);
        }
        at = stored_folder(ctx, id)?.parent;
    }
    Ok(false)
}

pub(crate) fn entry_holds(ctx: &QueryCtx, address: &str, holder: &str) -> Result<bool, Error> {
    let mut at = Some(holder.to_owned());
    while let Some(holding) = at {
        if holding == address {
            return Ok(true);
        }
        let row = ENTRIES.get(ctx, &address::read(&holding)?.key())?;
        at = match row.map(|row| row.parent) {
            Some(Parent::Entry(above)) => Some(above),
            _ => None,
        };
    }
    Ok(false)
}

fn make_folder(
    ctx: &ExecCtx,
    by: AccountNumber,
    name: String,
    description: &str,
    parent: Option<FolderId>,
    spot: &Spot,
    kept_for: Option<AccountNumber>,
) -> Result<FolderId, Error> {
    if let Some(parent) = parent {
        stored_folder(ctx, parent)?;
    }
    spot_stands(ctx, &under(parent), spot)?;
    let id = NEXT.get(ctx)?.unwrap_or(1);
    NEXT.put(ctx, &(id + 1));
    let position = place(ctx, &under(parent), spot, &Child::Folder(id))?;
    NAMED.insert(ctx, &(parent, name.clone(), id));
    let row = Folder {
        id,
        name,
        description: description.trim().to_owned(),
        parent,
        position,
        changed: stamp(ctx, by),
    };
    FOLDERS.put(ctx, &id, &row);
    if let Some(owner) = kept_for {
        KEPT_FOLDERS.put(ctx, &id, &owner);
        KEPT_BY.insert(ctx, &(owner, id));
    }
    finding::note(ctx, &row)?;
    Ok(id)
}

pub(crate) fn create_folder(
    ctx: &ExecCtx,
    name: &str,
    description: &str,
    parent: Option<FolderId>,
    spot: &Spot,
) -> Result<FolderId, Error> {
    let by = writer(ctx)?;
    writes_in(ctx, by, keeper(ctx, &under(parent))?)?;
    let name = named(ctx, name)?;
    let id = make_folder(ctx, by, name, description, parent, spot, None)?;
    ctx.set_return_data(abi::encode(&id));
    Ok(id)
}

pub(crate) fn create_kept(
    ctx: &ExecCtx,
    name: &str,
    description: &str,
    spot: &Spot,
) -> Result<FolderId, Error> {
    let by = writer(ctx)?;
    let name = named(ctx, name)?;
    let id = make_folder(ctx, by, name, description, None, spot, Some(by))?;
    ctx.set_return_data(abi::encode(&id));
    Ok(id)
}

pub(crate) fn note_kept_by_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let walked = KEPT_FOLDERS.batch(ctx, after.as_deref(), limit)?;
    for (folder, owner) in walked.rows {
        KEPT_BY.insert(ctx, &(owner, folder));
    }
    Ok(walked.next)
}

pub(crate) fn last_in_own_kept_folder(
    ctx: &ExecCtx,
    owner: AccountNumber,
    address: &str,
) -> Result<(), Error> {
    let own = KEPT_BY.scan(ctx, KEPT_BY.prefix_of(&owner).limit(1))?;
    let folder = match own.into_iter().next() {
        Some((_, folder)) => folder,
        None => {
            let name = "Personal Workspace".to_owned();
            make_folder(ctx, owner, name, "", None, &Spot::Last, Some(owner))?
        }
    };
    let parent = Parent::Folder(folder);
    let last = || position(ctx, &parent, &Spot::Last);
    seat(ctx, address, &parent, stamp(ctx, owner), last)
}

pub(crate) fn rename_folder(ctx: &ExecCtx, folder: FolderId, name: &str) -> Result<(), Error> {
    let by = writer(ctx)?;
    let mut row = stored_folder(ctx, folder)?;
    writes_in(ctx, by, keeper(ctx, &Parent::Folder(folder))?)?;
    let name = named(ctx, name)?;
    if row.name == name {
        return Ok(());
    }
    NAMED.remove(ctx, &(row.parent, row.name.clone(), folder));
    NAMED.insert(ctx, &(row.parent, name.clone(), folder));
    finding::let_go(ctx, &row)?;
    row.name = name;
    row.changed = stamp(ctx, by);
    FOLDERS.put(ctx, &folder, &row);
    finding::note(ctx, &row)
}

pub(crate) fn describe_folder(
    ctx: &ExecCtx,
    folder: FolderId,
    description: &str,
) -> Result<(), Error> {
    let by = writer(ctx)?;
    let mut row = stored_folder(ctx, folder)?;
    writes_in(ctx, by, keeper(ctx, &Parent::Folder(folder))?)?;
    let description = description.trim();
    if row.description == description {
        return Ok(());
    }
    row.description = description.to_owned();
    row.changed = stamp(ctx, by);
    FOLDERS.put(ctx, &folder, &row);
    Ok(())
}

fn moves_within_its_keeping(
    ctx: &QueryCtx,
    by: AccountNumber,
    folder: FolderId,
    parent: Option<FolderId>,
) -> Result<(), Error> {
    if let Some(owner) = KEPT_FOLDERS.get(ctx, &folder)? {
        writes_in(ctx, by, Some(owner))?;
        return match parent {
            None => Ok(()),
            Some(_) => Err(invalid(format!(
                "Personal Workspace {folder} stays at the top"
            ))),
        };
    }
    let from = keeper(ctx, &Parent::Folder(folder))?;
    let to = keeper(ctx, &under(parent))?;
    writes_in(ctx, by, from)?;
    writes_in(ctx, by, to)?;
    match from == to {
        true => Ok(()),
        false => Err(invalid(format!(
            "workspace folder {folder} does not go into or out of a Personal Workspace: move what it holds one by one"
        ))),
    }
}

pub(crate) fn move_folder(
    ctx: &ExecCtx,
    folder: FolderId,
    parent: Option<FolderId>,
    spot: &Spot,
) -> Result<(), Error> {
    let by = writer(ctx)?;
    let mut row = stored_folder(ctx, folder)?;
    if let Some(parent) = parent {
        stored_folder(ctx, parent)?;
    }
    moves_within_its_keeping(ctx, by, folder, parent)?;
    if folder_holds(ctx, folder, parent)? {
        return Err(invalid(format!(
            "\"{}\" does not go into itself or a folder it holds",
            row.name
        )));
    }
    spot_stands(ctx, &under(parent), spot)?;
    let child = Child::Folder(folder);
    lift(ctx, &under(row.parent), &row.position, &child)?;
    let position = place(ctx, &under(parent), spot, &child)?;
    NAMED.remove(ctx, &(row.parent, row.name.clone(), folder));
    NAMED.insert(ctx, &(parent, row.name.clone(), folder));
    row.parent = parent;
    row.position = position;
    row.changed = stamp(ctx, by);
    FOLDERS.put(ctx, &folder, &row);
    Ok(())
}

pub(crate) fn delete_folder(ctx: &ExecCtx, folder: FolderId) -> Result<(), Error> {
    let by = writer(ctx)?;
    let row = match standing_folder(ctx, folder)? {
        Some(row) => row,
        None if was_made(ctx, folder)? => return Ok(()),
        None => return Err(gone(ctx, folder)?),
    };
    let kept = keeper(ctx, &Parent::Folder(folder))?;
    writes_in(ctx, by, kept)?;
    let held_by_it = Holder::Folder(folder);
    let held = levels::first_held(ctx, &held_by_it)?;
    if let Some(would_be_shown) = held.filter(|_| kept.is_some()) {
        let held = said_from(ctx, &Parent::Folder(folder), &would_be_shown)?;
        return Err(wrong_state(format!(
            "\"{}\" sits in a Personal Workspace and still holds {held}: move or delete that first, though it may be over and not listed, so nothing in it is shown to others",
            row.name
        )));
    }
    let subfolders = NAMED.prefix_of(&Some(folder));
    let holds_a_folder = !NAMED.scan(ctx, subfolders.limit(1))?.is_empty();
    if holds_a_folder {
        return Err(wrong_state(format!(
            "\"{}\" holds folders: move or delete them first",
            row.name
        )));
    }
    for (_, _, child) in levels::held(ctx, &held_by_it)? {
        if let Child::Entry(held) = child {
            take_out(ctx, &held)?;
        }
    }
    lift(
        ctx,
        &under(row.parent),
        &row.position,
        &Child::Folder(folder),
    )?;
    finding::let_go(ctx, &row)?;
    NAMED.remove(ctx, &(row.parent, row.name, folder));
    FOLDERS.remove(ctx, &folder);
    if let Some(owner) = KEPT_FOLDERS.get(ctx, &folder)? {
        KEPT_FOLDERS.remove(ctx, &folder);
        KEPT_BY.remove(ctx, &(owner, folder));
    }
    Ok(())
}

fn refusal(ctx: &QueryCtx, by: AccountNumber, filing: &Filing) -> Result<Option<Error>, Error> {
    match unplaceable(ctx, &filing.address)? {
        Some(refused) => Ok(Some(refused)),
        None => refusal_there(ctx, by, filing),
    }
}

fn refusal_there(
    ctx: &QueryCtx,
    by: AccountNumber,
    filing: &Filing,
) -> Result<Option<Error>, Error> {
    if let Err(refused) = keep::filing(ctx, by, filing) {
        return Ok(Some(refused));
    }
    match &filing.parent {
        Parent::Top => Ok(None),
        Parent::Folder(folder) => match FOLDERS.has(ctx, folder) {
            true => Ok(None),
            false => gone(ctx, *folder).map(Some),
        },
        Parent::Entry(holder) => {
            if let Some(refused) = unplaceable(ctx, holder)? {
                return Ok(Some(refused));
            }
            let into_itself = entry_holds(ctx, &filing.address, holder)?;
            let address = shown(ctx, filing.address.clone())?;
            Ok(into_itself.then(|| {
                invalid(format!(
                    "{address} does not go under itself or an entry it holds"
                ))
            }))
        }
    }
}

fn file_one(ctx: &ExecCtx, by: AccountNumber, filing: &Filing) -> Result<(), Error> {
    let filing = &under_the_thing(ctx, filing)?;
    if let Some(refused) = refusal(ctx, by, filing)? {
        return Err(refused);
    }
    put_in_place(ctx, by, filing)
}

pub(crate) fn file_as_it_is_made(
    ctx: &ExecCtx,
    by: AccountNumber,
    filing: &Filing,
    register: impl FnOnce() -> Result<(), Error>,
) -> Result<(), Error> {
    let filing = &under_the_thing(ctx, filing)?;
    if let Some(refused) = refusal_there(ctx, by, filing)? {
        return Err(refused);
    }
    register()?;
    match of_this_network(by) {
        Ok(by) => put_in_place(ctx, by, filing),
        Err(_) => Ok(()),
    }
}

pub(crate) fn file_where_it_may(ctx: &ExecCtx, filing: &Filing) -> Result<(), Error> {
    let Ok(by) = writer(ctx) else {
        return Ok(());
    };
    let filing = &under_the_thing(ctx, filing)?;
    match refusal(ctx, by, filing)? {
        Some(_) => Ok(()),
        None => put_in_place(ctx, by, filing),
    }
}

fn put_in_place(ctx: &ExecCtx, by: AccountNumber, filing: &Filing) -> Result<(), Error> {
    let Filing {
        address,
        parent,
        spot,
    } = filing;
    spot_stands(ctx, parent, spot)?;
    placed_anew(ctx, address, parent)?;
    let at_its_spot = || position(ctx, parent, spot);
    seat(ctx, address, parent, stamp(ctx, by), at_its_spot)
}

pub(crate) fn seat(
    ctx: &ExecCtx,
    address: &str,
    parent: &Parent,
    changed: Stamp,
    position: impl FnOnce() -> Result<Vec<u8>, Error>,
) -> Result<(), Error> {
    let key = address::read(address)?.key();
    let child = Child::Entry(address.to_owned());
    let crosses = kept(ctx, &child)? != keeper(ctx, parent)?;
    if let Some(was) = stored_entry(ctx, &key)? {
        lift(ctx, &was.parent, &was.position, &child)?;
    }
    let row = Entry {
        address: address.to_owned(),
        parent: parent.clone(),
        position: position()?,
        changed,
    };
    levels::insert(ctx, &(holder(parent)?, row.position.clone(), child))?;
    ENTRIES.put(ctx, &key, &row);
    ENDED_KEPT.remove(ctx, &key);
    UNGROUPED.remove(ctx, &key);
    if crosses {
        tell(ctx, address)?;
    }
    Ok(())
}

pub(crate) fn file(ctx: &ExecCtx, filings: &[Filing]) -> Result<(), Error> {
    let by = writer(ctx)?;
    filings
        .iter()
        .try_for_each(|filing| file_one(ctx, by, filing))
}

pub(crate) fn file_kept(ctx: &ExecCtx, filings: &[Filing]) -> Result<(), Error> {
    let by = writer(ctx)?;
    let mut read_by_everyone = Vec::new();
    for filing in filings {
        let filing = &under_the_thing(ctx, filing)?;
        if let Some(refused) = refusal(ctx, by, filing)? {
            return Err(refused);
        }
        keep::stays_kept(ctx, filing)?;
        put_in_place(ctx, by, filing)?;
        if kept(ctx, &Child::Entry(filing.address.clone()))?.is_none() {
            read_by_everyone.push(shown(ctx, filing.address.clone())?);
        }
    }
    ctx.set_return_data(abi::encode(&Shown { read_by_everyone }));
    Ok(())
}

pub(crate) fn unfile(ctx: &ExecCtx, addresses: &[String]) -> Result<(), Error> {
    let by = writer(ctx)?;
    addresses.iter().try_for_each(|filed| {
        taking_out(ctx, by, filed)?;
        take_out(ctx, filed)
    })
}

pub(crate) fn unfile_kept(ctx: &ExecCtx, addresses: &[String]) -> Result<(), Error> {
    let by = writer(ctx)?;
    addresses
        .iter()
        .try_for_each(|filed| out_of_what_holds_it(ctx, by, filed))
}

fn out_of_what_holds_it(ctx: &ExecCtx, by: AccountNumber, filed: &str) -> Result<(), Error> {
    let owner = kept(ctx, &Child::Entry(filed.to_owned()))?;
    writes_in(ctx, by, owner)?;
    let (Some(_), Some(from)) = (owner, filed_under(ctx, filed)?) else {
        return take_out(ctx, filed);
    };
    let Some(kept_folder) = kept_folder_over(ctx, filed)? else {
        return Err(keep::everyone_would_read(ctx, filed)?);
    };
    let filing = Filing {
        address: filed.to_owned(),
        parent: Parent::Folder(kept_folder),
        spot: Spot::Last,
    };
    match filing.parent == from {
        true => Ok(()),
        false => file_one(ctx, by, &filing),
    }
}

fn kept_folder_over(ctx: &QueryCtx, filed: &str) -> Result<Option<FolderId>, Error> {
    let top = trail(ctx, filed)?.and_then(|steps| steps.into_iter().next());
    Ok(match top {
        Some(Step::Folder { folder, .. }) => KEPT_FOLDERS.has(ctx, &folder).then_some(folder),
        Some(Step::Entry(_)) | None => None,
    })
}

pub(crate) fn take_out(ctx: &ExecCtx, filed: &str) -> Result<(), Error> {
    let key = address::read(filed)?.key();
    let Some(was) = stored_entry(ctx, &key)? else {
        return Ok(());
    };
    let child = Child::Entry(was.address.clone());
    let kept_before = kept(ctx, &child)?;
    if kept_before.is_some() {
        leave_what_it_holds_in_its_place(ctx, &was)?;
    }
    lift(ctx, &was.parent, &was.position, &child)?;
    ENTRIES.remove(ctx, &key);
    settle_ungrouped(ctx, &key)?;
    let crosses = kept(ctx, &child)? != kept_before;
    if crosses {
        tell(ctx, filed)?;
    }
    Ok(())
}

fn leave_what_it_holds_in_its_place(ctx: &ExecCtx, going: &Entry) -> Result<(), Error> {
    let held_by_it = holder(&Parent::Entry(going.address.clone()))?;
    let its_place = Spot::Before(Child::Entry(going.address.clone()));
    for (_, position, child) in levels::held(ctx, &held_by_it)? {
        let Child::Entry(held) = &child else {
            continue;
        };
        let key = address::read(held)?.key();
        let Some(row) = ENTRIES.get(ctx, &key)? else {
            continue;
        };
        lift(ctx, &row.parent, &position, &child)?;
        let row = Entry {
            parent: going.parent.clone(),
            position: place(ctx, &going.parent, &its_place, &child)?,
            ..row
        };
        ENTRIES.put(ctx, &key, &row);
    }
    Ok(())
}

fn folder_named(
    ctx: &QueryCtx,
    by: AccountNumber,
    parent: Option<FolderId>,
    name: &str,
) -> Result<Option<FolderId>, Error> {
    let same_name = NAMED.prefix_of(&(parent, name.to_owned()));
    for (_, _, folder) in NAMED.scan(ctx, same_name)? {
        let kept = keeper(ctx, &Parent::Folder(folder))?;
        let is_anothers = kept.is_some_and(|owner| owner != by);
        if !is_anothers {
            return Ok(Some(folder));
        }
    }
    Ok(None)
}

/// Whose alone what `by` files along these folders is, as the first of them says.
pub(crate) fn keeper_along(
    ctx: &QueryCtx,
    by: AccountNumber,
    folders: &[String],
) -> Result<Option<AccountNumber>, Error> {
    let Some(first) = folders.first() else {
        return Ok(None);
    };
    match folder_named(ctx, by, None, &named(ctx, first)?)? {
        Some(folder) => keeper(ctx, &Parent::Folder(folder)),
        None => Ok(None),
    }
}

pub(crate) fn file_by_path(ctx: &ExecCtx, filed: &str, folders: &[String]) -> Result<(), Error> {
    let by = writer(ctx)?;
    address::read(filed)?;
    let names = folders.iter().map(|name| named(ctx, name));
    let names = names.collect::<Result<Vec<_>, _>>()?;
    let mut parent = None;
    for name in names {
        let folder = match folder_named(ctx, by, parent, &name)? {
            Some(folder) => folder,
            None => make_folder(ctx, by, name, "", parent, &Spot::Last, None)?,
        };
        parent = Some(folder);
    }
    let filing = Filing {
        address: filed.to_owned(),
        parent: under(parent),
        spot: Spot::Last,
    };
    file_one(ctx, by, &filing)
}

pub(crate) fn move_entries(
    ctx: &ExecCtx,
    program: &str,
    from: &str,
    to: &str,
) -> Result<(), Error> {
    let at = (program.to_owned(), from.to_owned());
    let below = (program.to_owned(), format!("{from}/"));
    let mut rows: Vec<_> = (ENTRIES.get(ctx, &at)?.into_iter())
        .map(|row| (at.clone(), row))
        .collect();
    rows.extend(ENTRIES.scan(ctx, beneath(ENTRIES.key(&below)))?);
    for (before, row) in rows {
        let Some(rest) = moved_rest(&before.1, from, to) else {
            continue;
        };
        let Some(now) = address::spelled(program, &rest) else {
            continue;
        };
        let row = filed_as_it_stands(ctx, row)?;
        let after = (program.to_owned(), rest);
        lift(
            ctx,
            &row.parent,
            &row.position,
            &Child::Entry(row.address.clone()),
        )?;
        let in_order = (
            holder(&row.parent)?,
            row.position.clone(),
            Child::Entry(now.clone()),
        );
        levels::insert(ctx, &in_order)?;
        ENTRIES.remove(ctx, &before);
        begins_again(ctx, &after, &now)?;
        let row = Entry {
            address: now,
            ..row
        };
        ENTRIES.put(ctx, &after, &row);
    }
    let held_by_it = Holder::Entry(program.to_owned(), from.to_owned());
    let held_below = Holder::Entry(program.to_owned(), format!("{from}/"));
    let mut held = levels::held(ctx, &held_by_it)?;
    held.extend(levels::scan(
        ctx,
        beneath(ORDER.key(&held_below)),
        beneath(LEVELS.key(&held_below)),
    )?);
    for (held_by, position, child) in held {
        let Holder::Entry(_, rest) = &held_by else {
            continue;
        };
        let Some(rest) = moved_rest(rest, from, to) else {
            continue;
        };
        let Some(holder_now) = address::spelled(program, &rest) else {
            continue;
        };
        levels::remove(ctx, &(held_by.clone(), position.clone(), child.clone()));
        let moved_holder = Holder::Entry(program.to_owned(), rest);
        levels::insert(ctx, &(moved_holder, position.clone(), child.clone()))?;
        let Child::Entry(held) = child else {
            continue;
        };
        let key = address::read(&held)?.key();
        let Some(mut row) = ENTRIES.get(ctx, &key)? else {
            continue;
        };
        row.parent = Parent::Entry(holder_now);
        row.position = position;
        ENTRIES.put(ctx, &key, &row);
    }
    Ok(())
}

pub(crate) fn folder(ctx: &QueryCtx, folder: FolderId) -> Result<Option<Folder>, Error> {
    match Reader::of(ctx).sees_child(&Child::Folder(folder))? {
        true => FOLDERS
            .get(ctx, &folder)?
            .map(|row| as_it_stands(ctx, row))
            .transpose(),
        false => Ok(None),
    }
}

fn placed(ctx: &QueryCtx, child: Child) -> Result<Placed, Error> {
    match child {
        Child::Folder(folder) => stored_folder(ctx, folder).map(Placed::Folder),
        Child::Entry(address) => stored_entry(ctx, &address::read(&address)?.key())?
            .map(Placed::Entry)
            .ok_or_else(|| not_found(format!("{address} is not filed"))),
    }
}

/// Whoever reads a level, where they may.
pub(crate) fn reading<'a>(ctx: &'a QueryCtx, parent: &Parent) -> Result<Reader<'a>, Error> {
    if let Parent::Folder(folder) = parent {
        stored_folder(ctx, *folder)?;
    }
    let reader = Reader::of(ctx);
    if !reader.sees(keeper(ctx, parent)?)? {
        return Err(unauthorized(
            "what sits in a Personal Workspace is read by its owner alone",
        ));
    }
    Ok(reader)
}

/// A page of the rows of a level that `rows` answers, but for another account's kept folders.
fn page_of(
    ctx: &QueryCtx,
    parent: &Parent,
    page: &PageRequest,
    rows: impl FnOnce(&QueryCtx, Range, Range) -> Result<Vec<levels::Row>, Error>,
) -> Result<PageResponse<Child>, Error> {
    let reader = reading(ctx, parent)?;
    let held_by = holder(parent)?;
    let listing = page.listing(ctx, ORDER.key(&held_by))?;
    let in_order = listing.scan_ahead(&ORDER.key(&held_by));
    let held = rows(ctx, in_order, LEVELS.prefix_of(&held_by))?;
    let mut page = listing.reply(held.into_iter().map(|row| (ORDER.key(&row), row.2)));
    let mut read = Vec::new();
    for child in page.items {
        let kept_for = match &child {
            Child::Folder(folder) => KEPT_FOLDERS.get(ctx, folder)?,
            Child::Entry(_) => None,
        };
        if reader.sees(kept_for)? {
            read.push(child);
        }
    }
    page.items = read;
    Ok(page)
}

pub(crate) fn level(
    ctx: &QueryCtx,
    parent: &Parent,
    page: &PageRequest,
) -> Result<PageResponse<Placed>, Error> {
    page_of(ctx, parent, page, levels::shown)?.try_map(|child| placed(ctx, child))
}

pub(crate) fn whole_level(
    ctx: &QueryCtx,
    parent: &Parent,
    page: &PageRequest,
) -> Result<PageResponse<Sits>, Error> {
    page_of(ctx, parent, page, levels::scan)?.try_map(|child| {
        let is_over = is_over(ctx, &child)?;
        let placed = placed(ctx, child)?;
        Ok(Sits { placed, is_over })
    })
}

pub(crate) fn filed_under(ctx: &QueryCtx, filed: &str) -> Result<Option<Parent>, Error> {
    let Ok(filed) = address::read(filed) else {
        return Ok(None);
    };
    let parent = ENTRIES.get(ctx, &filed.key())?.map(|row| row.parent);
    Ok(match parent {
        Some(Parent::Folder(folder)) => FOLDERS.has(ctx, &folder).then_some(Parent::Folder(folder)),
        other => other,
    })
}

pub(crate) fn where_filed(
    ctx: &QueryCtx,
    addresses: &[String],
) -> Result<Vec<(String, Option<Parent>)>, Error> {
    let reader = Reader::of(ctx);
    let shown = |filed: &String| {
        let parent = match filed_under(ctx, filed)? {
            Some(parent) => reader.sees(keeper(ctx, &parent)?)?.then_some(parent),
            None => None,
        };
        Ok((filed.clone(), parent))
    };
    addresses.iter().map(shown).collect()
}

/// One level an entry sits within.
pub(crate) enum Above {
    Folder(Folder),
    Entry(String),
}

fn trail(ctx: &QueryCtx, filed: &str) -> Result<Option<Vec<Step>>, Error> {
    let step = |above| match above {
        Above::Folder(Folder { id, name, .. }) => Step::Folder { folder: id, name },
        Above::Entry(address) => Step::Entry(address),
    };
    let within = above(ctx, filed)?;
    Ok(within.map(|within| within.into_iter().map(step).collect()))
}

fn above(ctx: &QueryCtx, filed: &str) -> Result<Option<Vec<Above>>, Error> {
    match filed_under(ctx, filed)? {
        Some(parent) => what_it_is_in(ctx, parent).map(Some),
        None => Ok(None),
    }
}

/// `parent` and all it is within, from the top down.
fn what_it_is_in(ctx: &QueryCtx, mut parent: Parent) -> Result<Vec<Above>, Error> {
    let mut within = Vec::new();
    loop {
        parent = match parent {
            Parent::Top => break,
            Parent::Folder(folder) => {
                let folder = stored_folder(ctx, folder)?;
                let parent = under(folder.parent);
                within.push(Above::Folder(folder));
                parent
            }
            Parent::Entry(address) => {
                let above = filed_under(ctx, &address)?;
                within.push(Above::Entry(address));
                match above {
                    Some(above) => above,
                    None => break,
                }
            }
        };
    }
    within.reverse();
    Ok(within)
}

type Trails = Vec<(String, Option<Vec<Step>>)>;

pub(crate) fn trails(ctx: &QueryCtx, addresses: &[String]) -> Result<Trails, Error> {
    let reader = Reader::of(ctx);
    let shown = |filed: &String| {
        let steps = match reader.sees_child(&Child::Entry(filed.clone()))? {
            true => trail(ctx, filed)?,
            false => None,
        };
        Ok((filed.clone(), steps))
    };
    addresses.iter().map(shown).collect()
}

/// What something sits within, from the top down, and its position there.
pub(crate) type Located = (Vec<Above>, Vec<u8>);

pub(crate) fn located(ctx: &QueryCtx, child: &Child) -> Result<Option<Located>, Error> {
    if !Reader::of(ctx).sees_child(child)? {
        return Ok(None);
    }
    Ok(match child {
        Child::Folder(folder) => match standing_folder(ctx, *folder)? {
            Some(row) => Some((what_it_is_in(ctx, under(row.parent))?, row.position)),
            None => None,
        },
        Child::Entry(filed) => match above(ctx, filed)? {
            Some(within) => {
                let entry = stored_entry(ctx, &address::read(filed)?.key())?;
                entry.map(|entry| (within, entry.position))
            }
            None => None,
        },
    })
}

fn holds_what_goes_on(ctx: &QueryCtx, address: &str) -> Result<bool, Error> {
    match holder(&Parent::Entry(address.to_owned())) {
        Ok(held) => levels::holds_what_goes_on(ctx, &held),
        Err(_) => Ok(false),
    }
}

pub(crate) fn holding(ctx: &QueryCtx, addresses: &[String]) -> Result<Vec<(String, bool)>, Error> {
    let reader = Reader::of(ctx);
    let shown = |held: &String| {
        let holds = match reader.sees_child(&Child::Entry(held.clone()))? {
            true => holds_what_goes_on(ctx, held)?,
            false => false,
        };
        Ok((held.clone(), holds))
    };
    addresses.iter().map(shown).collect()
}
