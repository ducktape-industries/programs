//! The extension index: each head file whose name has an extension, by extension and then newest
//! created first, kept by every commit and filled for the files before it by `IndexExtensions`;
//! `FindByExtension` answers a page of it.
use ::program::{BlobId, Error, ExecCtx, QueryCtx, Range, Reply, invalid};

use crate::objects::{At, tree};
use crate::paths::{join, segments};
use crate::queries::info;
use crate::sight::Sight;
use crate::state::{
    BY_EXTENSION, COUNT, DIFFS, EXTENSION_OF, EXTENSION_WALK, ExtensionWalk, HEAD, Indexed,
    RECORDED_FROM, newest_first,
};
use crate::{DiffKind, EntryInfo, Node, Op, PageRequest, PageResponse};

const UNDATED: u64 = 0;

pub(crate) fn extension(name: &str) -> Option<&str> {
    let (stem, extension) = name.rsplit_once('.')?;
    let named = !stem.is_empty() && !extension.is_empty();
    named.then_some(extension)
}

fn extension_of_path(path: &str) -> Option<&str> {
    path.rsplit_once('/').and_then(|(_, name)| extension(name))
}

fn index(ctx: &ExecCtx, path: String, extension: String, created: u64, node: Node) {
    let key = (extension.clone(), newest_first(created), path.clone());
    BY_EXTENSION.put(ctx, &key, &node);
    EXTENSION_OF.put(ctx, &path, &Indexed { extension, created });
}

fn unindex(ctx: &ExecCtx, path: &str, row: &Indexed) -> Result<Option<Node>, Error> {
    let key = (
        row.extension.clone(),
        newest_first(row.created),
        path.to_owned(),
    );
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
    let mut beneath = EXTENSION_OF.key(&());
    beneath.extend_from_slice(path.as_bytes());
    beneath.push(b'/');
    rows.extend(EXTENSION_OF.scan(ctx, Range::prefix(beneath))?);
    Ok(rows)
}

pub(crate) fn clear(ctx: &ExecCtx, at: &[String]) -> Result<(), Error> {
    for (path, row) in at_or_beneath(ctx, &join(at))? {
        unindex(ctx, &path, &row)?;
    }
    Ok(())
}

pub(crate) fn put(
    ctx: &ExecCtx,
    at: &[String],
    node: Node,
    over_a_file: bool,
) -> Result<(), Error> {
    let path = join(at);
    let rewritten = EXTENSION_OF.get(ctx, &path)?;
    clear(ctx, at)?;
    let Some(extension) = extension_of_path(&path).map(str::to_owned) else {
        return Ok(());
    };
    let created = match (rewritten, over_a_file) {
        (Some(row), _) => row.created,
        (None, true) => UNDATED,
        (None, false) => this_commit(ctx)?,
    };
    index(ctx, path, extension, created, node);
    Ok(())
}

fn this_commit(ctx: &QueryCtx) -> Result<u64, Error> {
    Ok(COUNT.get(ctx)?.unwrap_or(0) + 1)
}

pub(crate) fn rename(
    ctx: &ExecCtx,
    from: &[String],
    to: &[String],
    moved_file: Option<Node>,
) -> Result<(), Error> {
    let (old, new) = (join(from), join(to));
    let unindexed = !EXTENSION_OF.has(ctx, &old);
    for (path, row) in at_or_beneath(ctx, &old)? {
        let node = unindex(ctx, &path, &row)?;
        let landed = format!("{new}{}", &path[old.len()..]);
        let extension = extension_of_path(&landed).map(str::to_owned);
        if let (Some(node), Some(extension)) = (node, extension) {
            index(ctx, landed, extension, row.created, node);
        }
    }
    if let (true, Some(node)) = (unindexed, moved_file) {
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
    index(ctx, path, extension, created, node);
    Ok(())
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

pub(crate) fn index_extensions(ctx: &ExecCtx, limit: u32) -> Result<(), Error> {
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
    if goes_on {
        let scheduler = ctx.env().role(abi::role::SCHEDULER)?.clone();
        let again = scheduler_contract::Op::Schedule {
            height: ctx.env().height.saturating_add(1),
            target: ctx.env().program.clone(),
            payload: abi::encode(&Op::IndexExtensions { limit }),
        };
        ctx.emit(scheduler, &again, Reply::None);
    }
    ctx.set_return_data(abi::encode(&goes_on));
    Ok(())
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
    for _ in 0..limit {
        let Some((folder, id)) = folder_from(ctx, &head.root, &next)? else {
            return history_from(ctx, until);
        };
        let mut path = folder.clone();
        for (name, node) in tree(ctx, &id)?.entries {
            path.push(name);
            found_in_tree(ctx, join(&path), node);
            path.pop();
        }
        match crate::hold::next_folder(ctx, &head.root, &folder)? {
            Some((after, _)) => next = after,
            None => return history_from(ctx, until),
        }
    }
    Ok(ExtensionWalk::Tree { next, until })
}

fn found_in_tree(ctx: &ExecCtx, path: String, node: Node) {
    let Node::File { .. } = node else {
        return;
    };
    let Some(extension) = extension_of_path(&path).map(str::to_owned) else {
        return;
    };
    if !EXTENSION_OF.has(ctx, &path) {
        index(ctx, path, extension, UNDATED, node);
    }
}

fn folder_from(
    ctx: &ExecCtx,
    root: &BlobId,
    from: &[String],
) -> Result<Option<(Vec<String>, BlobId)>, Error> {
    let mut id = *root;
    for name in from {
        let below = tree(ctx, &id)?.entries.get(name).cloned();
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
    for _ in 0..limit {
        if next > until {
            return Ok(ExtensionWalk::Done);
        }
        for entry in DIFFS.get(ctx, &next)?.unwrap_or_default() {
            if matches!(entry.kind, DiffKind::Added) {
                created_at(ctx, &entry.path, next)?;
            }
        }
        next += 1;
    }
    Ok(match next > until {
        true => ExtensionWalk::Done,
        false => ExtensionWalk::History { next, until },
    })
}

fn created_at(ctx: &ExecCtx, added: &str, seq: u64) -> Result<(), Error> {
    for (path, row) in at_or_beneath(ctx, added)? {
        let added_since = row.created < seq;
        if !added_since {
            continue;
        }
        if let Some(node) = unindex(ctx, &path, &row)? {
            index(ctx, path, row.extension, seq, node);
        }
    }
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
    let rows = BY_EXTENSION
        .scan(ctx, listing.scan_ahead(&under))?
        .into_iter()
        .map(|(key, node)| (BY_EXTENSION.key(&key), (key.2, node)));
    let mut found = listing.reply(rows);
    let sight = Sight::of(ctx);
    let mut seen = Vec::with_capacity(found.items.len());
    for (path, node) in std::mem::take(&mut found.items) {
        if !sight.hides(&segments(&path)?)? {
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
