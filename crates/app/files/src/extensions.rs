//! What the head's entries are indexed by: the commit that made each and its extension, a row a path,
//! and from it the files of an extension, newest created first, and the words of its name (`names.rs`).
//! Every commit keeps them, and an upgrade's walk filled them for the files before.
use ::program::{BlobId, Error, ExecCtx, QueryCtx, Range, invalid, wrong_state};

use crate::objects::{At, Folders};
use crate::paths::{join, segments};
use crate::queries::info;
use crate::sight::Sight;
use crate::state::{
    BY_EXTENSION, COUNT, DATED_TO, DIFFS, DatedTo, EXTENSION_OF, EXTENSION_WALK, ExtensionWalk,
    HEAD, Indexed, RECORDED_FROM, newest_first,
};
use crate::tour;
use crate::tree::{Met, TreeEdit};
use crate::{DiffKind, EntryInfo, Node, PageRequest, PageResponse};

const UNDATED: u64 = 0;
pub(crate) const ENTRIES_A_RUN: u64 = 25;

pub(crate) fn extension(name: &str) -> Option<&str> {
    let (stem, extension) = name.rsplit_once('.')?;
    let named = !stem.is_empty() && !extension.is_empty();
    named.then_some(extension)
}

fn extension_of_path(path: &str) -> Option<&str> {
    path.rsplit_once('/').and_then(|(_, name)| extension(name))
}

fn index(ctx: &ExecCtx, path: String, met: Met, created: u64) -> Result<u64, Error> {
    let (extension, file) = match met {
        Met::File(file) => (extension_of_path(&path).unwrap_or_default(), Some(file)),
        Met::Another => ("", None),
    };
    let row = Indexed {
        extension: extension.to_owned(),
        created,
    };
    let was = EXTENSION_OF.get(ctx, &path)?;
    let named_already = was.as_ref().is_some_and(|was| was.created == created);
    let named = match named_already {
        true => 0,
        false => crate::names::keep(ctx, &path, created)?,
    };
    if let Some(was) = was.filter(|was| *was != row) {
        BY_EXTENSION.remove(ctx, &key(&path, &was));
        if !named_already {
            crate::names::forget_date(ctx, &path, was.created);
        }
    }
    if let Some(file) = file.filter(|_| !row.extension.is_empty()) {
        BY_EXTENSION.put(ctx, &key(&path, &row), &file);
    }
    EXTENSION_OF.put(ctx, &path, &row);
    Ok(named)
}

fn key(path: &str, row: &Indexed) -> (String, u64, String) {
    (
        row.extension.clone(),
        newest_first(row.created),
        path.to_owned(),
    )
}

fn unindex(ctx: &ExecCtx, path: &str, row: &Indexed) {
    BY_EXTENSION.remove(ctx, &key(path, row));
    EXTENSION_OF.remove(ctx, &path.to_owned());
    crate::names::forget(ctx, path, row.created);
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
        unindex(ctx, &path, &row);
    }
    Ok(())
}

pub(crate) fn created(ctx: &QueryCtx, at: &[String], is_kept: bool) -> Result<u64, Error> {
    if !is_kept {
        return this_commit(ctx);
    }
    let row = EXTENSION_OF.get(ctx, &join(at))?;
    Ok(row.map_or(UNDATED, |row| row.created))
}

pub(crate) fn put(ctx: &ExecCtx, at: &[String], met: Met, created: u64) -> Result<(), Error> {
    index(ctx, join(at), met, created)?;
    Ok(())
}

pub(crate) fn put_older(ctx: &ExecCtx, path: String, node: Node) -> Result<u64, Error> {
    match EXTENSION_OF.get(ctx, &path)? {
        Some(row) => crate::names::keep(ctx, &path, row.created),
        None => index(ctx, path, Met::of(node), UNDATED),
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
    let predates_the_index = !EXTENSION_OF.has(ctx, &old);
    for (path, row) in at_or_beneath(ctx, &old)? {
        let landed = format!("{new}{}", &path[old.len()..]);
        if let Some(met) = moved_to.met(&segments(&landed)?)? {
            index(ctx, landed, met, row.created)?;
        }
        unindex(ctx, &path, &row);
    }
    let met = moved_to.met(to)?;
    if let Some(Met::Another) = met {
        rewind(ctx, from, to)?;
    }
    if let (true, Some(met)) = (predates_the_index, met) {
        index(ctx, new, met, UNDATED)?;
    }
    Ok(())
}

fn rewind(ctx: &ExecCtx, from: &[String], to: &[String]) -> Result<(), Error> {
    let back = match EXTENSION_WALK.get(ctx)? {
        Some(ExtensionWalk::Tree { next, until }) => {
            tour::taken_back(&next, from, to).map(|next| ExtensionWalk::Tree { next, until })
        }
        _ => None,
    };
    if let Some(back) = back {
        EXTENSION_WALK.put(ctx, &back);
    }
    crate::names::rewind(ctx, from, to)
}

pub(crate) fn index_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    let walk = match EXTENSION_WALK.get(ctx)? {
        Some(walk) => walk,
        None => ExtensionWalk::Tree {
            next: Vec::new(),
            until: COUNT.get(ctx)?.unwrap_or(0),
        },
    };
    let walk = match walk {
        ExtensionWalk::Done => ExtensionWalk::Done,
        ExtensionWalk::Tree { next, until } => match tour::index_past(ctx, next, limit)? {
            Some(next) => ExtensionWalk::Tree { next, until },
            None => history_from(ctx, until)?,
        },
        ExtensionWalk::History { next, until } => replay(ctx, next, until, limit)?,
    };
    let goes_on = walk != ExtensionWalk::Done;
    EXTENSION_WALK.put(ctx, &walk);
    Ok(goes_on)
}

fn history_from(ctx: &QueryCtx, until: u64) -> Result<ExtensionWalk, Error> {
    Ok(match RECORDED_FROM.get(ctx)? {
        Some(first) if first <= until => ExtensionWalk::History { next: first, until },
        _ => ExtensionWalk::Done,
    })
}

fn replay(ctx: &ExecCtx, mut next: u64, until: u64, limit: u64) -> Result<ExtensionWalk, Error> {
    let mut room = ENTRIES_A_RUN;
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
    let file = BY_EXTENSION.get(ctx, &key(&path, &row))?;
    index(ctx, path, file.map_or(Met::Another, Met::File), commit)?;
    Ok(())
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
    let filled = EXTENSION_WALK.get(ctx)? == Some(ExtensionWalk::Done);
    if !filled {
        return Err(wrong_state(
            "the files committed before this index are not all in it yet: the walk an upgrade starts brings them, a page at a time, and CarryOn starts it where no upgrade has",
        ));
    }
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
