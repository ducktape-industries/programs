//! What sits in a folder, found by the words of the folder's name and called by that name and by what
//! its own program calls it. The words of each folder are kept as it is named, but for one within a
//! kept folder, whose name its owner alone reads.
use std::collections::BTreeMap;

use ::program::{Error, ExecCtx, QueryCtx, Range, wrong_state};
use identity_contract::name;
use store::found::{FoundBy, FoundLink};
use store::{Indexed, PageRows, labels};

use crate::keep::keeper;
use crate::names::shown;
use crate::rules::level;
use crate::state::{BY_NAME, FOLDERS};
use crate::{Folder, FolderId, PageRequest, PageResponse, Parent, Placed};

pub(crate) const NOTED: Indexed = Indexed::new("by-name-whole");

/// A folder's name from one of its words on, and the folder.
type Word = (String, FolderId);

/// An entry's address, and the name of the folder it was found by.
type Within = (String, String);

fn words(ctx: &QueryCtx, folder: &Folder) -> Result<Vec<Word>, Error> {
    if keeper(ctx, &Parent::Folder(folder.id))?.is_some() {
        return Ok(Vec::new());
    }
    let name = name::key(&folder.name);
    let words = name::words(&name).map(|rest| (rest.to_owned(), folder.id));
    Ok(words.collect())
}

pub(crate) fn note(ctx: &ExecCtx, folder: &Folder) -> Result<(), Error> {
    for word in words(ctx, folder)? {
        BY_NAME.insert(ctx, &word);
    }
    Ok(())
}

pub(crate) fn let_go(ctx: &ExecCtx, folder: &Folder) -> Result<(), Error> {
    for word in words(ctx, folder)? {
        BY_NAME.remove(ctx, &word);
    }
    Ok(())
}

pub(crate) fn note_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    NOTED.page(ctx, &FOLDERS, limit, |_, folder| note(ctx, &folder))
}

pub(crate) fn links(
    ctx: &QueryCtx,
    typed: &str,
    page: &PageRequest,
) -> Result<PageResponse<FoundLink>, Error> {
    if !NOTED.whole(ctx)? {
        return Err(wrong_state(
            "the names of the folders made before this version are still being read: ask again \
             once they are",
        ));
    }
    let starts = name::key(typed);
    let listing = page.listing(ctx, PageRequest::scope_of(&("links-found", &starts)))?;
    let words = BY_NAME.scan(ctx, Range::prefix(BY_NAME.starting(&starts)))?;
    let folders = words.into_iter().map(|word| (word, ()));
    let found = listing.each(folders, |word, (), page| within(ctx, &starts, word, page))?;
    called(ctx, found)
}

fn within(
    ctx: &QueryCtx,
    starts: &str,
    (rest, folder): &Word,
    page: &PageRequest,
) -> Result<PageRows<Within>, Error> {
    let none = PageRows {
        items: Vec::new(),
        next: None,
    };
    let Some(Folder { name, .. }) = FOLDERS.get(ctx, folder)? else {
        return Ok(none);
    };
    let key = name::key(&name);
    let first = name::words(&key).find(|rest| rest.starts_with(starts));
    if first != Some(rest.as_str()) {
        return Ok(none);
    }
    let level = level(ctx, &Parent::Folder(*folder), page)?;
    Ok(PageRows::from(level.filter_map(|placed| match placed {
        Placed::Entry(entry) => Some((entry.address, name.clone())),
        Placed::Folder(_) => None,
    })))
}

fn called(ctx: &QueryCtx, found: PageResponse<Within>) -> Result<PageResponse<FoundLink>, Error> {
    let found = found.try_map(|(address, folder)| Ok((shown(ctx, address)?, folder)))?;
    let mut paths: BTreeMap<String, Vec<Vec<String>>> = BTreeMap::new();
    for (address, _) in &found.items {
        if let Some((program, path)) = ducklink::parts(address) {
            paths.entry(program).or_default().push(path);
        }
    }
    let mut names = BTreeMap::new();
    for (program, paths) in paths {
        for (path, name) in labels::asked_each(ctx, &program, paths)? {
            names.insert((program.clone(), path), name);
        }
    }
    Ok(found.filter_map(|(address, folder)| {
        let name = names.get(&ducklink::parts(&address)?)?;
        Some(FoundLink {
            name: format!("{folder} / {name}"),
            address,
            beside: String::new(),
            by: FoundBy::Name,
        })
    }))
}
