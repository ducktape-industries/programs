//! The extension index: each head file whose name has an extension, by extension and then newest
//! created first, kept by every commit and filled for the files before it by `IndexExtensions`;
//! `FindByExtension` answers a page of it, of the rows whose path has a file in the head.
use ::program::{BlobId, Error, ExecCtx, QueryCtx, Range, invalid};

use crate::objects::{At, Folders, folder};
use crate::paths::{join, segments};
use crate::queries::info;
use crate::sight::Sight;
use crate::state::{
    BY_EXTENSION, COUNT, DATED_TO, DIFFS, DatedTo, EXTENSION_OF, EXTENSION_WALK, ExtensionWalk,
    HEAD, Indexed, RECORDED_FROM, newest_first,
};
use crate::tree::TreeEdit;
use crate::{DiffKind, EntryInfo, Node, Op, PageRequest, PageResponse};

const UNDATED: u64 = 0;
pub(crate) const FILES_A_RUN: u64 = 200;

pub(crate) fn extension(name: &str) -> Option<&str> {
    let (stem, extension) = name.rsplit_once('.')?;
    let named = !stem.is_empty() && !extension.is_empty();
    named.then_some(extension)
}

fn extension_of_path(path: &str) -> Option<&str> {
    path.rsplit_once('/').and_then(|(_, name)| extension(name))
}

fn index(
    ctx: &ExecCtx,
    path: String,
    extension: String,
    created: u64,
    node: Node,
) -> Result<(), Error> {
    if let Some(row) = EXTENSION_OF.get(ctx, &path)? {
        unindex(ctx, &path, &row)?;
    }
    let key = (extension.clone(), newest_first(created), path.clone());
    BY_EXTENSION.put(ctx, &key, &node);
    EXTENSION_OF.put(ctx, &path, &Indexed { extension, created });
    Ok(())
}

fn key(path: &str, row: &Indexed) -> (String, u64, String) {
    (
        row.extension.clone(),
        newest_first(row.created),
        path.to_owned(),
    )
}

fn unindex(ctx: &ExecCtx, path: &str, row: &Indexed) -> Result<Option<Node>, Error> {
    let key = key(path, row);
    let node = BY_EXTENSION.get(ctx, &key)?;
    BY_EXTENSION.remove(ctx, &key);
    EXTENSION_OF.remove(ctx, &path.to_owned());
    Ok(node)
}

fn at_or_beneath(ctx: &QueryCtx, path: &str) -> Result<Vec<(String, Indexed)>, Error> {
    let mut rows: Vec<_> = EXTENSION_OF
        .get(ctx, &path.to_owned())?
        .map(|row| (path.to_owned(), row))
        .into_iter()
        .collect();
    rows.extend(EXTENSION_OF.scan(ctx, beneath(path))?);
    Ok(rows)
}

fn beneath(path: &str) -> Range {
    let mut beneath = EXTENSION_OF.key(&());
    beneath.extend_from_slice(path.as_bytes());
    beneath.push(b'/');
    Range::prefix(beneath)
}

pub(crate) fn forget(ctx: &ExecCtx, at: &[String]) -> Result<(), Error> {
    let path = join(at);
    if let Some(row) = EXTENSION_OF.get(ctx, &path)? {
        unindex(ctx, &path, &row)?;
    }
    Ok(())
}

pub(crate) fn created(ctx: &QueryCtx, at: &[String], over_a_file: bool) -> Result<u64, Error> {
    if !over_a_file {
        return this_commit(ctx);
    }
    let row = EXTENSION_OF.get(ctx, &join(at))?;
    Ok(row.map_or(UNDATED, |row| row.created))
}

pub(crate) fn put(ctx: &ExecCtx, at: &[String], node: Node, created: u64) -> Result<(), Error> {
    let path = join(at);
    match extension_of_path(&path).map(str::to_owned) {
        Some(extension) => index(ctx, path, extension, created, node),
        None => Ok(()),
    }
}

fn this_commit(ctx: &QueryCtx) -> Result<u64, Error> {
    Ok(COUNT.get(ctx)?.unwrap_or(0) + 1)
}

pub(crate) fn rename(
    ctx: &ExecCtx,
    from: &[String],
    to: &[String],
    moved_to: &TreeEdit,
) -> Result<(), Error> {
    let (old, new) = (join(from), join(to));
    let unindexed = !EXTENSION_OF.has(ctx, &old);
    for (path, row) in at_or_beneath(ctx, &old)? {
        let landed = format!("{new}{}", &path[old.len()..]);
        let moved = moved_to.has_a_file_at(&segments(&landed)?)?;
        let node = unindex(ctx, &path, &row)?.filter(|_| moved);
        let extension = extension_of_path(&landed).map(str::to_owned);
        if let (Some(node), Some(extension)) = (node, extension) {
            index(ctx, landed, extension, row.created, node)?;
        }
    }
    if let (true, Some(node)) = (unindexed, moved_to.file(to)?) {
        gained_an_extension(ctx, new, node)?;
    }
    rewind(ctx, to)
}

fn gained_an_extension(ctx: &ExecCtx, path: String, node: Node) -> Result<(), Error> {
    let Some(extension) = extension_of_path(&path).map(str::to_owned) else {
        return Ok(());
    };
    let created = match EXTENSION_WALK.get(ctx)? {
        Some(ExtensionWalk::Done) => this_commit(ctx)?,
        _ => UNDATED,
    };
    index(ctx, path, extension, created, node)
}

fn rewind(ctx: &ExecCtx, to: &[String]) -> Result<(), Error> {
    let Some(ExtensionWalk::Tree { next, until }) = EXTENSION_WALK.get(ctx)? else {
        return Ok(());
    };
    let Some((_, parent)) = to.split_last() else {
        return Ok(());
    };
    if parent < next.as_slice() {
        let next = parent.to_vec();
        EXTENSION_WALK.put(ctx, &ExtensionWalk::Tree { next, until });
    }
    Ok(())
}

pub(crate) fn dated_from_the_start(ctx: &ExecCtx) {
    EXTENSION_WALK.put(ctx, &ExtensionWalk::Done);
}

pub(crate) fn index_extensions(ctx: &ExecCtx, limit: u32) -> Result<(), Error> {
    let goes_on = index_page(ctx, limit)?;
    ctx.set_return_data(abi::encode(&goes_on));
    match goes_on {
        true => scheduler_contract::again_next_block(ctx, &Op::IndexExtensions { limit }),
        false => Ok(()),
    }
}

pub(crate) fn index_page(ctx: &ExecCtx, limit: u32) -> Result<bool, Error> {
    if limit == 0 {
        return Err(invalid("IndexExtensions takes a limit of at least 1"));
    }
    let walk = match EXTENSION_WALK.get(ctx)? {
        Some(walk) => walk,
        None => ExtensionWalk::Tree {
            next: Vec::new(),
            until: COUNT.get(ctx)?.unwrap_or(0),
        },
    };
    let walk = match walk {
        ExtensionWalk::Done => ExtensionWalk::Done,
        ExtensionWalk::Tree { next, until } => walk_tree(ctx, next, until, limit)?,
        ExtensionWalk::History { next, until } => replay(ctx, next, until, limit)?,
    };
    let goes_on = walk != ExtensionWalk::Done;
    EXTENSION_WALK.put(ctx, &walk);
    Ok(goes_on)
}

fn walk_tree(
    ctx: &ExecCtx,
    mut next: Vec<String>,
    until: u64,
    limit: u32,
) -> Result<ExtensionWalk, Error> {
    let Some(head) = HEAD.get(ctx)? else {
        return Ok(ExtensionWalk::Done);
    };
    let mut room = FILES_A_RUN;
    for _ in 0..limit {
        let Some((at, id)) = folder_from(ctx, &head.root, &next)? else {
            return history_from(ctx, until);
        };
        let mut path = at.clone();
        for entry in folder(ctx, &id, At::Head)?.nodes() {
            if room == 0 {
                return Ok(ExtensionWalk::Tree { next: at, until });
            }
            let (name, node) = entry?;
            path.push(name.to_owned());
            room -= u64::from(newly_indexed(ctx, join(&path), node)?);
            path.pop();
        }
        match crate::hold::next_folder(ctx, &head.root, &at)? {
            Some((after, _)) => next = after,
            None => return history_from(ctx, until),
        }
    }
    Ok(ExtensionWalk::Tree { next, until })
}

fn newly_indexed(ctx: &ExecCtx, path: String, node: Node) -> Result<bool, Error> {
    let Node::File { .. } = node else {
        return Ok(false);
    };
    let Some(extension) = extension_of_path(&path).map(str::to_owned) else {
        return Ok(false);
    };
    let indexed = match EXTENSION_OF.get(ctx, &path)? {
        Some(row) => BY_EXTENSION.get(ctx, &key(&path, &row))?,
        None => None,
    };
    let already = indexed.as_ref() == Some(&node);
    if !already {
        index(ctx, path, extension, UNDATED, node)?;
    }
    Ok(!already)
}

fn folder_from(
    ctx: &ExecCtx,
    root: &BlobId,
    from: &[String],
) -> Result<Option<(Vec<String>, BlobId)>, Error> {
    let mut id = *root;
    for name in from {
        let below = folder(ctx, &id, At::Head)?.node(name)?;
        let Some(Node::Dir { tree: child, .. }) = below else {
            return crate::hold::next_folder(ctx, root, from);
        };
        id = child;
    }
    Ok(Some((from.to_vec(), id)))
}

fn history_from(ctx: &QueryCtx, until: u64) -> Result<ExtensionWalk, Error> {
    Ok(match RECORDED_FROM.get(ctx)? {
        Some(first) if first <= until => ExtensionWalk::History { next: first, until },
        _ => ExtensionWalk::Done,
    })
}

fn replay(ctx: &ExecCtx, mut next: u64, until: u64, limit: u32) -> Result<ExtensionWalk, Error> {
    let mut room = FILES_A_RUN;
    for _ in 0..limit {
        if next > until {
            return Ok(ExtensionWalk::Done);
        }
        let dated_whole = date_commit(ctx, next, &mut room)?;
        if !dated_whole {
            break;
        }
        next += 1;
    }
    Ok(match next > until {
        true => ExtensionWalk::Done,
        false => ExtensionWalk::History { next, until },
    })
}

fn date_commit(ctx: &ExecCtx, commit: u64, room: &mut u64) -> Result<bool, Error> {
    let kept = DATED_TO.get(ctx)?;
    if kept.is_some() {
        DATED_TO.remove(ctx);
    }
    let its_own = kept.filter(|place| place.commit == commit);
    let mut place = its_own.unwrap_or(DatedTo {
        commit,
        entry: 0,
        after: None,
    });
    let entries = DIFFS.get(ctx, &commit)?.unwrap_or_default();
    while let Some(entry) = entries.get(place.entry as usize) {
        if matches!(entry.kind, DiffKind::Added) {
            if *room == 0 {
                DATED_TO.put(ctx, &place);
                return Ok(false);
            }
            place.after = date_added(ctx, &entry.path, commit, place.after.take(), room)?;
            if place.after.is_some() {
                continue;
            }
        }
        place.entry += 1;
    }
    Ok(true)
}

fn date_added(
    ctx: &ExecCtx,
    added: &str,
    commit: u64,
    after: Option<String>,
    room: &mut u64,
) -> Result<Option<String>, Error> {
    if let Some(row) = EXTENSION_OF.get(ctx, &added.to_owned())? {
        date_file(ctx, added.to_owned(), row, commit)?;
    }
    let left = match after {
        Some(after) => beneath(added).after(EXTENSION_OF.key(&after)),
        None => beneath(added),
    };
    let rows = EXTENSION_OF.scan(ctx, left.limit(*room))?;
    let met = rows.len() as u64;
    let last = rows.last().map(|(path, _)| path.clone());
    let more_may_follow = met == *room;
    for (path, row) in rows {
        date_file(ctx, path, row, commit)?;
    }
    *room = room.saturating_sub(met + 1);
    Ok(last.filter(|_| more_may_follow))
}

fn date_file(ctx: &ExecCtx, path: String, row: Indexed, commit: u64) -> Result<(), Error> {
    let added_since = row.created < commit;
    if !added_since {
        return Ok(());
    }
    match unindex(ctx, &path, &row)? {
        Some(node) => index(ctx, path, row.extension, commit, node),
        None => Ok(()),
    }
}

pub(crate) fn find(
    ctx: &QueryCtx,
    extension: &str,
    page: &PageRequest,
) -> Result<(Option<BlobId>, PageResponse<EntryInfo>), Error> {
    let plain = !extension.is_empty() && !extension.contains(['.', '/']);
    if !plain {
        return Err(invalid(format!(
            "{extension:?} is no extension: the text after a name's last dot, not empty, without . or /"
        )));
    }
    let under = BY_EXTENSION.key(&(extension.to_owned(),));
    let listing = page.listing(ctx, under.clone())?;
    let Some(head) = HEAD.get(ctx)? else {
        return Ok((None, listing.reply(Vec::<(Vec<u8>, EntryInfo)>::new())));
    };
    let rows = BY_EXTENSION
        .scan(ctx, listing.scan_ahead(&under))?
        .into_iter()
        .map(|(key, node)| (BY_EXTENSION.key(&key), (key.2, node)));
    let mut found = listing.reply(rows);
    let sight = Sight::of(ctx);
    let folders = Folders::of(ctx);
    let tree = TreeEdit::over(&folders, Some(head.root));
    let mut seen = Vec::with_capacity(found.items.len());
    for (path, node) in std::mem::take(&mut found.items) {
        let at = segments(&path)?;
        let shown = tree.has_a_file_at(&at)? && !sight.hides(&at)?;
        if shown {
            seen.push(info(ctx, path, node, At::Head)?);
        }
    }
    let entries = PageResponse {
        height: found.height,
        items: seen,
        next: found.next,
    };
    Ok((Some(head.id), entries))
}
