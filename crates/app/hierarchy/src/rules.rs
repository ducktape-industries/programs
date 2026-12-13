//! What each op checks and writes and each query answers: any account of this network places
//! folders and entries among their siblings; a folder holding a folder is not deleted, a deleted
//! folder's entries answer Ungrouped, and an entry's first filing takes the next arrival number.
use ::program::{
    AccountNumber, Error, ExecCtx, QueryCtx, Range, invalid, not_found, unauthorized, wrong_state,
};

use crate::address::{self, Address};
use crate::order::between;
use crate::state::{
    ARRIVAL, ARRIVED, ENTRIES, ENTRY_ROW, FOLDER_ROW, FOLDERS, Holder, LAST_ARRIVAL, LEVELS, NAMED,
    NEXT, held_by_entries_of,
};
use crate::{
    Arrival, Arrivals, Child, Entry, Filing, Folder, FolderId, PageRequest, PageResponse, Parent,
    Placed, Spot, Stamp,
};

fn writer(ctx: &ExecCtx) -> Result<AccountNumber, Error> {
    let account = ctx.sender_account()?;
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

fn named(name: &str) -> Result<String, Error> {
    let name = name.trim();
    if name.is_empty() {
        return Err(invalid("a folder's name is not blank"));
    }
    Ok(name.to_owned())
}

fn stored_folder(ctx: &QueryCtx, folder: FolderId) -> Result<Folder, Error> {
    FOLDERS
        .get(ctx, &folder)?
        .ok_or_else(|| not_found(format!("there is no workspace folder {folder}")))
}

fn under(parent: Option<FolderId>) -> Parent {
    match parent {
        Some(folder) => Parent::Folder(folder),
        None => Parent::Top,
    }
}

fn holder(parent: &Parent) -> Result<Holder, Error> {
    Ok(match parent {
        Parent::Top => Holder::Top,
        Parent::Folder(folder) => Holder::Folder(*folder),
        Parent::Entry(address) => {
            let Address { program, rest } = address::read(address)?;
            Holder::Entry(program, rest)
        }
    })
}

fn kind_of(child: &Child) -> u8 {
    match child {
        Child::Folder(_) => FOLDER_ROW,
        Child::Entry(_) => ENTRY_ROW,
    }
}

fn placed_at(ctx: &QueryCtx, child: &Child) -> Result<(Parent, Vec<u8>), Error> {
    match child {
        Child::Folder(folder) => {
            let row = stored_folder(ctx, *folder)?;
            Ok((under(row.parent), row.position))
        }
        Child::Entry(address) => {
            let row = ENTRIES
                .get(ctx, &address::read(address)?.key())?
                .ok_or_else(|| not_found(format!("{address} is not filed")))?;
            Ok((row.parent, row.position))
        }
    }
}

fn first_key(ctx: &QueryCtx, range: Range) -> Result<Option<Vec<u8>>, Error> {
    let rows = LEVELS.scan(ctx, range.limit(1))?;
    Ok(rows.into_iter().next().map(|(_, _, position, _)| position))
}

fn position(ctx: &QueryCtx, parent: &Parent, kind: u8, spot: &Spot) -> Result<Vec<u8>, Error> {
    let held_by = holder(parent)?;
    let siblings = LEVELS.prefix_of(&(held_by.clone(), kind));
    match spot {
        Spot::First => {
            let first = first_key(ctx, siblings)?;
            Ok(between(&[], first.as_deref()))
        }
        Spot::Last => {
            let last = first_key(ctx, siblings.reverse())?;
            Ok(between(last.as_deref().unwrap_or(&[]), None))
        }
        Spot::After(sibling) => {
            let is_another_kind = kind_of(sibling) != kind;
            if is_another_kind {
                return Err(invalid(
                    "a folder goes after a folder, and an entry after an entry",
                ));
            }
            let (sibling_parent, sibling_position) = placed_at(ctx, sibling)?;
            let is_elsewhere = sibling_parent != *parent;
            if is_elsewhere {
                return Err(invalid(format!(
                    "{sibling:?} does not sit where this goes, so nothing goes right after it there"
                )));
            }
            let mut after_sibling =
                LEVELS.key(&(held_by, kind, sibling_position.clone(), sibling.clone()));
            after_sibling.push(0);
            let next = first_key(ctx, Range::new(after_sibling, siblings.end.clone()))?;
            Ok(between(&sibling_position, next.as_deref()))
        }
    }
}

fn place(ctx: &ExecCtx, parent: &Parent, spot: &Spot, child: &Child) -> Result<Vec<u8>, Error> {
    let kind = kind_of(child);
    let position = position(ctx, parent, kind, spot)?;
    LEVELS.insert(
        ctx,
        &(holder(parent)?, kind, position.clone(), child.clone()),
    );
    Ok(position)
}

fn lift(ctx: &ExecCtx, parent: &Parent, position: &[u8], child: &Child) -> Result<(), Error> {
    let row = (
        holder(parent)?,
        kind_of(child),
        position.to_vec(),
        child.clone(),
    );
    LEVELS.remove(ctx, &row);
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

fn entry_holds(ctx: &QueryCtx, address: &str, holder: &str) -> Result<bool, Error> {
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
) -> Result<FolderId, Error> {
    if let Some(parent) = parent {
        stored_folder(ctx, parent)?;
    }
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
    let id = make_folder(ctx, by, named(name)?, description, parent, spot)?;
    ctx.set_return_data(abi::encode(&id));
    Ok(id)
}

pub(crate) fn rename_folder(ctx: &ExecCtx, folder: FolderId, name: &str) -> Result<(), Error> {
    let by = writer(ctx)?;
    let mut row = stored_folder(ctx, folder)?;
    let name = named(name)?;
    if row.name == name {
        return Ok(());
    }
    NAMED.remove(ctx, &(row.parent, row.name.clone(), folder));
    NAMED.insert(ctx, &(row.parent, name.clone(), folder));
    row.name = name;
    row.changed = stamp(ctx, by);
    FOLDERS.put(ctx, &folder, &row);
    Ok(())
}

pub(crate) fn describe_folder(
    ctx: &ExecCtx,
    folder: FolderId,
    description: &str,
) -> Result<(), Error> {
    let by = writer(ctx)?;
    let mut row = stored_folder(ctx, folder)?;
    let description = description.trim();
    if row.description == description {
        return Ok(());
    }
    row.description = description.to_owned();
    row.changed = stamp(ctx, by);
    FOLDERS.put(ctx, &folder, &row);
    Ok(())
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
    if folder_holds(ctx, folder, parent)? {
        return Err(invalid(format!(
            "workspace folder {folder} does not go into itself or a folder it holds"
        )));
    }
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
    writer(ctx)?;
    let row = stored_folder(ctx, folder)?;
    let subfolders = LEVELS.prefix_of(&(Holder::Folder(folder), FOLDER_ROW));
    let holds_a_folder = first_key(ctx, subfolders)?.is_some();
    if holds_a_folder {
        return Err(wrong_state(format!(
            "workspace folder {folder} holds folders: move or delete them first"
        )));
    }
    lift(
        ctx,
        &under(row.parent),
        &row.position,
        &Child::Folder(folder),
    )?;
    NAMED.remove(ctx, &(row.parent, row.name, folder));
    FOLDERS.remove(ctx, &folder);
    Ok(())
}

fn file_one(ctx: &ExecCtx, by: AccountNumber, filing: &Filing) -> Result<(), Error> {
    let filed = address::read(&filing.address)?;
    match &filing.parent {
        Parent::Top => {}
        Parent::Folder(folder) => {
            stored_folder(ctx, *folder)?;
        }
        Parent::Entry(holder) => {
            address::read(holder)?;
            if entry_holds(ctx, &filing.address, holder)? {
                return Err(invalid(format!(
                    "{} does not go under itself or an entry it holds",
                    filing.address
                )));
            }
        }
    }
    let key = filed.key();
    let child = Child::Entry(filing.address.clone());
    let was = ENTRIES.get(ctx, &key)?;
    if let Some(was) = &was {
        lift(ctx, &was.parent, &was.position, &child)?;
    }
    let position = place(ctx, &filing.parent, &filing.spot, &child)?;
    let row = Entry {
        address: filing.address.clone(),
        parent: filing.parent.clone(),
        position,
        changed: stamp(ctx, by),
    };
    ENTRIES.put(ctx, &key, &row);
    match was {
        Some(_) => Ok(()),
        None => arrive(ctx, &key, &filing.address),
    }
}

pub(crate) fn file(ctx: &ExecCtx, filings: &[Filing]) -> Result<(), Error> {
    let by = writer(ctx)?;
    filings
        .iter()
        .try_for_each(|filing| file_one(ctx, by, filing))
}

pub(crate) fn unfile(ctx: &ExecCtx, addresses: &[String]) -> Result<(), Error> {
    writer(ctx)?;
    for filed in addresses {
        let key = address::read(filed)?.key();
        if let Some(was) = ENTRIES.get(ctx, &key)? {
            lift(
                ctx,
                &was.parent,
                &was.position,
                &Child::Entry(filed.clone()),
            )?;
            ENTRIES.remove(ctx, &key);
            depart(ctx, &key)?;
        }
    }
    Ok(())
}

fn arrive(ctx: &ExecCtx, key: &(String, String), address: &str) -> Result<(), Error> {
    let number = LAST_ARRIVAL.get(ctx)?.unwrap_or(0) + 1;
    LAST_ARRIVAL.put(ctx, &number);
    ARRIVED.put(ctx, &number, &address.to_owned());
    ARRIVAL.put(ctx, key, &number);
    Ok(())
}

fn depart(ctx: &ExecCtx, key: &(String, String)) -> Result<(), Error> {
    if let Some(number) = ARRIVAL.get(ctx, key)? {
        ARRIVAL.remove(ctx, key);
        ARRIVED.remove(ctx, &number);
    }
    Ok(())
}

fn folder_named(
    ctx: &QueryCtx,
    parent: Option<FolderId>,
    name: &str,
) -> Result<Option<FolderId>, Error> {
    let same_name = NAMED.prefix_of(&(parent, name.to_owned()));
    let rows = NAMED.scan(ctx, same_name.limit(1))?;
    Ok(rows.into_iter().next().map(|(_, _, folder)| folder))
}

pub(crate) fn file_by_path(ctx: &ExecCtx, filed: &str, folders: &[String]) -> Result<(), Error> {
    let by = writer(ctx)?;
    address::read(filed)?;
    let mut parent = None;
    for name in folders {
        let name = named(name)?;
        let folder = match folder_named(ctx, parent, &name)? {
            Some(folder) => folder,
            None => make_folder(ctx, by, name, "", parent, &Spot::Last)?,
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

fn rename_entries(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    for ((_, rest), _) in ENTRIES.scan(ctx, ENTRIES.prefix_of(&from.to_owned()))? {
        let named_before = (from.to_owned(), rest.clone());
        let Some(row) = ENTRIES.get(ctx, &named_before)? else {
            continue;
        };
        let Some(moved) = address::spelled(to, &rest) else {
            continue;
        };
        ENTRIES.remove(ctx, &named_before);
        lift(
            ctx,
            &row.parent,
            &row.position,
            &Child::Entry(row.address.clone()),
        )?;
        let level_row = (
            holder(&row.parent)?,
            ENTRY_ROW,
            row.position.clone(),
            Child::Entry(moved.clone()),
        );
        LEVELS.insert(ctx, &level_row);
        let row = Entry {
            address: moved,
            ..row
        };
        if let Some(number) = ARRIVAL.get(ctx, &named_before)? {
            ARRIVAL.remove(ctx, &named_before);
            ARRIVAL.put(ctx, &(to.to_owned(), rest.clone()), &number);
            ARRIVED.put(ctx, &number, &row.address);
        }
        ENTRIES.put(ctx, &(to.to_owned(), rest), &row);
    }
    Ok(())
}

fn rehome_what_entries_hold(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    for (held_by, kind, position, child) in LEVELS.scan(ctx, held_by_entries_of(from))? {
        let Holder::Entry(_, rest) = &held_by else {
            continue;
        };
        let Some(holder_now) = address::spelled(to, rest) else {
            continue;
        };
        let moved_holder = Holder::Entry(to.to_owned(), rest.clone());
        LEVELS.remove(
            ctx,
            &(held_by.clone(), kind, position.clone(), child.clone()),
        );
        LEVELS.insert(ctx, &(moved_holder, kind, position, child.clone()));
        let Child::Entry(held) = child else {
            continue;
        };
        let key = address::read(&held)?.key();
        let Some(mut row) = ENTRIES.get(ctx, &key)? else {
            continue;
        };
        row.parent = Parent::Entry(holder_now);
        ENTRIES.put(ctx, &key, &row);
    }
    Ok(())
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    rename_entries(ctx, from, to)?;
    rehome_what_entries_hold(ctx, from, to)
}

pub(crate) fn folder(ctx: &QueryCtx, folder: FolderId) -> Result<Option<Folder>, Error> {
    FOLDERS.get(ctx, &folder)
}

fn placed(ctx: &QueryCtx, child: Child) -> Result<Placed, Error> {
    match child {
        Child::Folder(folder) => stored_folder(ctx, folder).map(Placed::Folder),
        Child::Entry(address) => ENTRIES
            .get(ctx, &address::read(&address)?.key())?
            .map(Placed::Entry)
            .ok_or_else(|| not_found(format!("{address} is not filed"))),
    }
}

pub(crate) fn level(
    ctx: &QueryCtx,
    parent: &Parent,
    page: &PageRequest,
) -> Result<PageResponse<Placed>, Error> {
    if let Parent::Folder(folder) = parent {
        stored_folder(ctx, *folder)?;
    }
    LEVELS
        .range_of(ctx, &holder(parent)?, page)?
        .try_map(|(_, _, _, child)| placed(ctx, child))
}

fn filed_under(ctx: &QueryCtx, filed: &str) -> Result<Option<Parent>, Error> {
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
    addresses
        .iter()
        .map(|filed| Ok((filed.clone(), filed_under(ctx, filed)?)))
        .collect()
}

fn holds_entries(ctx: &QueryCtx, address: &str) -> Result<bool, Error> {
    let Ok(held) = holder(&Parent::Entry(address.to_owned())) else {
        return Ok(false);
    };
    let first = PageRequest {
        after: None,
        limit: Some(1),
    };
    Ok(!LEVELS.range_of(ctx, &held, &first)?.items.is_empty())
}

pub(crate) fn holding(ctx: &QueryCtx, addresses: &[String]) -> Result<Vec<(String, bool)>, Error> {
    addresses
        .iter()
        .map(|held| Ok((held.clone(), holds_entries(ctx, held)?)))
        .collect()
}

pub(crate) fn arrivals(ctx: &QueryCtx, after: u64, limit: Option<u64>) -> Result<Arrivals, Error> {
    let last = LAST_ARRIVAL.get(ctx)?.unwrap_or(0);
    let limit = limit.unwrap_or(store::LISTED);
    let arrived = match limit {
        0 => Vec::new(),
        limit => {
            let since = ARRIVED.prefix_of(&after).start;
            let scan = ARRIVED.prefix_of(&()).after(since).limit(limit);
            ARRIVED
                .scan(ctx, scan)?
                .into_iter()
                .map(|(number, address)| Arrival { number, address })
                .collect()
        }
    };
    Ok(Arrivals { arrived, last })
}
