//! The files directly in one folder at a commit, or as merging that commit into another would leave
//! them: the folder's own three-way merge, a file that does not merge named as such.
use std::collections::BTreeMap;

use ::program::{Error, QueryCtx, wrong_state};
use abi::open::Open;
use gitcore::merge::Base;
use gitcore::{Mode, Objects, Oid};
use store::Listing;

use crate::made_from::ThroughSquashes;
use crate::reads::{Reading, compare_reads, reading};
use crate::state::load_bounds;
use crate::{Content, FileRead, FolderFile, PageResponse};

#[derive(Clone)]
enum Found {
    Held(Oid),
    Merged(Vec<u8>),
    Unmerged,
}

type Files = BTreeMap<Vec<u8>, Found>;

pub(crate) fn folder(
    ctx: &QueryCtx,
    repo: &str,
    at: &str,
    into: Option<&str>,
    path: &[u8],
    listing: &Listing,
) -> Result<PageResponse<Open<FolderFile>>, Error> {
    let bounds = load_bounds(ctx)?;
    let reads = into.map_or(bounds.tree_walk, |_| compare_reads(&bounds));
    let reading = reading(ctx, repo, &bounds, reads)?;
    let ours = folder_at(&reading, at, path)?;
    let files = match into {
        None => held(&reading, ours)?,
        Some(into) => merged(&reading, at, into, path, ours)?,
    };
    let files: Vec<(Vec<u8>, Found)> = files.into_iter().collect();
    listing.slice(&files)?.try_map(|(name, found)| {
        let read = read(&reading, found)?.into();
        Ok(FolderFile { name, read }.into())
    })
}

fn folder_at(reading: &Reading<'_>, at: &str, path: &[u8]) -> Result<Option<Oid>, Error> {
    let root = reading.tree_id(at)?;
    folder_in(reading, &reading.store, root, path)
}

fn folder_in(
    reading: &Reading<'_>,
    store: &impl Objects,
    root: Oid,
    path: &[u8],
) -> Result<Option<Oid>, Error> {
    if path.is_empty() {
        return Ok(Some(root));
    }
    let found = gitcore::walk::tree_at_path(store, &root, path);
    let folder = reading
        .result(found)?
        .filter(|entry| entry.mode == Mode::Directory);
    Ok(folder.map(|entry| entry.id))
}

fn is_a_file(mode: Mode) -> bool {
    matches!(mode, Mode::Regular | Mode::Executable)
}

fn held(reading: &Reading<'_>, folder: Option<Oid>) -> Result<Files, Error> {
    let Some(folder) = folder else {
        return Ok(Files::new());
    };
    let entries = reading.tree(&folder)?.entries.into_iter();
    let files = entries.filter(|entry| is_a_file(entry.mode));
    Ok(files
        .map(|entry| (entry.name, Found::Held(entry.id)))
        .collect())
}

fn merged(
    reading: &Reading<'_>,
    at: &str,
    into: &str,
    path: &[u8],
    ours: Option<Oid>,
) -> Result<Files, Error> {
    let theirs = folder_at(reading, into, path)?;
    if ours == theirs {
        return held(reading, ours);
    }
    let reach = crate::ops::reach(reading.bounds);
    let source = reading.commit_id(reading.oid(at)?)?;
    let target = reading.commit_id(reading.oid(into)?)?;
    let store = reading.store.without_a_page();
    let history = ThroughSquashes::between(store, &[source], &[target], reach.walk);
    let history = reading.result(history)?;
    let bases = gitcore::walk::squash_bases(&history, &source, &target, reach.walk);
    let base = Base::of(&history, &reading.result(bases)?, reach);
    let Some(base) = reading.result(base)? else {
        return held(reading, ours);
    };
    let at_base = folder_in(reading, &base, base.tree, path)?;
    if at_base == ours {
        return held(reading, theirs);
    }
    if at_base == theirs {
        return held(reading, ours);
    }
    let (Some(ours), Some(theirs)) = (ours, theirs) else {
        return Err(wrong_state(format!(
            "the change and its target both changed {}, and one of them removed it",
            String::from_utf8_lossy(path)
        )));
    };
    let merge = reading.result(gitcore::merge::trees(
        &base,
        at_base.as_ref(),
        &ours,
        &theirs,
        reach.lines,
    ))?;
    let tree = match merge.objects.get(&merge.tree) {
        Some(object) => reading.result(gitcore::Tree::parse(&object.body, reading.hash))?,
        None => reading.tree(&merge.tree)?,
    };
    let mut files = Files::new();
    for entry in tree.entries.into_iter().filter(|e| is_a_file(e.mode)) {
        let found = match merge.objects.get(&entry.id) {
            Some(object) => Found::Merged(object.body.clone()),
            None => Found::Held(entry.id),
        };
        files.insert(entry.name, found);
    }
    let in_this_folder = |path: &&Vec<u8>| !path.contains(&b'/');
    let clashed = merge.conflicts.iter().map(|conflict| &conflict.path);
    for name in clashed.filter(in_this_folder) {
        files.insert(name.clone(), Found::Unmerged);
    }
    Ok(files)
}

fn read(reading: &Reading<'_>, found: Found) -> Result<FileRead, Error> {
    let bytes = match found {
        Found::Unmerged => return Ok(FileRead::Unmerged),
        Found::Merged(bytes) => bytes,
        Found::Held(id) => {
            let blob = reading.blob(&id, None)?;
            match blob.content {
                Content::Text => blob.bytes,
                Content::Oversize => return Ok(FileRead::Oversize { size: blob.size }),
                Content::Binary | Content::Gitlink => return Ok(FileRead::Binary),
            }
        }
    };
    Ok(String::from_utf8(bytes).map_or(FileRead::Binary, FileRead::Text))
}
