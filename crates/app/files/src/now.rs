//! What stands at each path now. A folder that just moved answers from its tree until its rows
//! follow it. Rows older than a parent say nothing about what stands beneath that parent.
use std::collections::BTreeMap;

use ::program::{BlobId, Error, ExecCtx, QueryCtx, corrupt};

use crate::folder::Folder;
use crate::objects::{At, Folders};
use crate::paths::{join, segments};
use crate::state::{FOLDERS, HEAD, STANDS, STANDS_WHOLE, TOUCHED};
use crate::tables::{FolderNow, Standing, Stands};
use crate::tour::{Entry, ROWS_A_RUN, entry_past};
use crate::tree::{Reach, TreeEdit, reach};
use crate::{AccountNumber, DiffEntry, Node};

/// Where a path is looked up.
#[derive(Clone, Copy)]
pub(crate) enum Tree {
    /// Among what stands now, by the rows of the path itself.
    Now,
    /// Beneath the root of one snapshot.
    Of(BlobId, At),
}

impl Tree {
    /// What stands now. An upgrade's walk gives the entries made before these rows theirs, and until
    /// it is through the head is read as any snapshot is.
    pub(crate) fn now(ctx: &QueryCtx) -> Result<Tree, Error> {
        let is_walked = STANDS_WHOLE.get(ctx)? == Some(true);
        let head = match is_walked {
            true => None,
            false => HEAD.get(ctx)?,
        };
        Ok(head.map_or(Tree::Now, |head| Tree::Of(head.root, At::Head)))
    }

    pub(crate) fn at(self) -> At {
        match self {
            Tree::Now => At::Head,
            Tree::Of(_, at) => at,
        }
    }

    /// What is at a path itself, through no link.
    pub(crate) fn node(self, folders: &Folders, path: &[String]) -> Result<Option<Node>, Error> {
        Ok(match reach(folders, self, path)? {
            Reach::Reached(node) => Some(node),
            Reach::Linked { depth, target } if depth + 1 == path.len() => {
                Some(Node::Symlink { target })
            }
            Reach::Linked { .. } | Reach::Missing => None,
        })
    }

    pub(crate) fn folder<'a>(
        self,
        folders: &Folders<'a>,
        path: &[String],
    ) -> Result<Option<Folder<'a>>, Error> {
        match self.node(folders, path)? {
            Some(Node::Dir { tree, .. }) => folders.at(&tree, self.at()).map(Some),
            Some(Node::File { .. } | Node::Symlink { .. }) | None => Ok(None),
        }
    }

    /// What is at a path itself, through no link, and nothing of what a folder holds.
    pub(crate) fn itself(self, folders: &Folders, path: &[String]) -> Result<Option<Made>, Error> {
        let Some((name, above)) = path.split_last() else {
            return Ok(Some(Made {
                is: Standing::Folder,
                creator: None,
            }));
        };
        if let Tree::Now = self {
            return match down(folders, path)? {
                Way::Ends(depth, row) => {
                    let its_own = row.filter(|_| depth + 1 == path.len());
                    Ok(its_own.map(|Stands { is, creator, .. }| {
                        let is = match is {
                            Standing::Landed => Standing::Folder,
                            other => other,
                        };
                        Made { is, creator }
                    }))
                }
                Way::In(tree, depth) => tree.itself(folders, &path[depth..]),
            };
        }
        let Some(folder) = self.folder(folders, above)? else {
            return Ok(None);
        };
        let Some(node) = folder.node(name)? else {
            return Ok(None);
        };
        Ok(Some(Made {
            is: node.into(),
            creator: folder.creator(name)?,
        }))
    }
}

/// What a path is itself, and the account that made it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Made {
    pub(crate) is: Standing,
    pub(crate) creator: Option<AccountNumber>,
}

/// Where the way down a path by the rows leads.
enum Way {
    /// To its last row, and how deep that is: the path's own, or that of the file or link above it
    /// which ends the way, or none where nothing stands.
    Ends(usize, Option<Stands>),
    /// To the tree of a folder that landed, in which the path goes on from this depth.
    In(Tree, usize),
}

fn down(folders: &Folders, path: &[String]) -> Result<Way, Error> {
    let mut since = 0;
    for depth in 0..path.len() {
        let at = join(&path[..=depth]);
        let row = folders.stands(at.clone())?;
        let row = row.filter(|row| row.since >= since);
        let goes_on = depth + 1 < path.len();
        match (goes_on, row) {
            (true, Some(row)) if row.is == Standing::Folder => since = row.since,
            (true, Some(row)) if row.is == Standing::Landed => {
                let FolderNow { tree, .. } = tree_of(folders.ctx(), &at)?;
                return Ok(Way::In(Tree::Of(tree, At::Head), depth + 1));
            }
            (_, ends_here) => return Ok(Way::Ends(depth, ends_here)),
        }
    }
    Ok(Way::Ends(0, None))
}

pub(crate) fn reach_now(folders: &Folders, path: &[String]) -> Result<Reach, Error> {
    if path.is_empty() {
        return match HEAD.get(folders.ctx())? {
            Some(head) => reach(folders, Tree::Of(head.root, At::Head), path),
            None => Ok(Reach::Missing),
        };
    }
    let (depth, row) = match down(folders, path)? {
        Way::Ends(depth, row) => (depth, row),
        Way::In(tree, above) => {
            return Ok(match reach(folders, tree, &path[above..])? {
                Reach::Linked { depth, target } => Reach::Linked {
                    depth: above + depth,
                    target,
                },
                reached => reached,
            });
        }
    };
    let is_its_own = depth + 1 == path.len();
    Ok(match row.map(|row| row.is) {
        Some(Standing::Folder | Standing::Landed) => {
            let FolderNow { tree, entries } = tree_of(folders.ctx(), &join(path))?;
            Reach::Reached(Node::Dir { tree, entries })
        }
        Some(Standing::File { file, size, exec }) if is_its_own => {
            Reach::Reached(Node::File { file, size, exec })
        }
        Some(Standing::Symlink { target }) => Reach::Linked { depth, target },
        Some(Standing::File { .. }) | None => Reach::Missing,
    })
}

fn tree_of(ctx: &QueryCtx, path: &String) -> Result<FolderNow, Error> {
    FOLDERS.get(ctx, path)?.ok_or_else(|| {
        corrupt(
            "folder/",
            path.as_bytes(),
            "a folder stands there and files keeps no tree of it",
        )
    })
}

/// A folder that a commit moved.
pub(crate) struct Landed {
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) tree: FolderNow,
}

/// What a commit leaves at each path it named, or made on the way to one.
pub(crate) struct Outcome(BTreeMap<String, Option<Made>>);

impl Outcome {
    pub(crate) fn of(edit: &TreeEdit, changed: &[DiffEntry]) -> Result<Outcome, Error> {
        let outcome = changed.iter().map(|entry| {
            let stands = edit.stands(&segments(&entry.path)?)?;
            Ok::<_, Error>((entry.path.clone(), stands))
        });
        outcome.collect::<Result<_, _>>().map(Outcome)
    }

    pub(crate) fn keep(
        self,
        ctx: &ExecCtx,
        seq: u64,
        written: Vec<(Vec<String>, FolderNow)>,
        landed: &[Landed],
    ) {
        let Outcome(mut stands) = self;
        for Landed { to, tree, .. } in landed {
            let at = stands.get_mut(to).and_then(Option::as_mut);
            if let Some(made) = at.filter(|made| made.is == Standing::Folder) {
                made.is = Standing::Landed;
                FOLDERS.put(ctx, to, tree);
            }
        }
        for (path, stands) in stands {
            match stands {
                Some(made) => put(ctx, &path, made, seq),
                None => forget(ctx, &path),
            }
        }
        for (path, tree) in written {
            let path = join(&path);
            if STANDS.has(ctx, &path) {
                FOLDERS.put(ctx, &path, &tree);
            }
        }
    }
}

pub(crate) fn follow(ctx: &ExecCtx, entry: Entry, since: u64) -> Result<(), Error> {
    let path = join(&entry.path);
    let is_kept = STANDS
        .get(ctx, &path)?
        .is_some_and(|row| row.since >= since);
    if is_kept {
        return Ok(());
    }
    put_tree(ctx, &path, &entry.node);
    let made = Made {
        is: entry.node.into(),
        creator: entry.creator,
    };
    put(ctx, &path, made, since);
    Ok(())
}

fn put(ctx: &ExecCtx, path: &String, Made { is, creator }: Made, since: u64) {
    let is_a_folder = matches!(is, Standing::Folder | Standing::Landed);
    if !is_a_folder {
        FOLDERS.remove(ctx, path);
    }
    STANDS.put(ctx, path, &Stands { since, is, creator });
}

fn put_tree(ctx: &ExecCtx, path: &String, node: &Node) {
    if let Node::Dir { tree, entries } = *node {
        FOLDERS.put(ctx, path, &FolderNow { tree, entries });
    }
}

pub(crate) fn forget(ctx: &ExecCtx, path: &String) {
    STANDS.remove(ctx, path);
    FOLDERS.remove(ctx, path);
}

/// Gives the head's entries made before these rows theirs, in path order, each since the newest
/// commit that named it or a folder above it.
pub(crate) fn walk(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
    walk_on(ctx, after, ROWS_A_RUN)
}

pub(crate) fn walk_on(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    entries: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let mut past: Vec<String> = moves::cursor(after)?.unwrap_or_default();
    let head = HEAD.get(ctx)?;
    let folders = Folders::of(ctx);
    for _ in 0..entries {
        let entry = match &head {
            Some(head) => entry_past(&folders, &head.root, &past, |_| Ok(false))?,
            None => None,
        };
        let Some(entry) = entry else {
            STANDS_WHOLE.put(ctx, &true);
            return Ok(None);
        };
        let Entry {
            path,
            node,
            creator,
        } = entry;
        put_tree(ctx, &join(&path), &node);
        let since = last_named(ctx, &path)?;
        if !has_landed(ctx, &join(&path), since)? {
            let is = node.into();
            put(ctx, &join(&path), Made { is, creator }, since);
        }
        past = path;
    }
    Ok(Some(abi::encode(&past)))
}

pub(crate) fn has_landed(ctx: &QueryCtx, path: &String, since: u64) -> Result<bool, Error> {
    let row = STANDS.get(ctx, path)?.filter(|row| row.since >= since);
    Ok(row.is_some_and(|row| row.is == Standing::Landed))
}

pub(crate) fn has_followed(ctx: &ExecCtx, path: &String) -> Result<(), Error> {
    if let Some(row) = STANDS.get(ctx, path)? {
        let is = Standing::Folder;
        STANDS.put(ctx, path, &Stands { is, ..row });
    }
    Ok(())
}

fn last_named(ctx: &QueryCtx, path: &[String]) -> Result<u64, Error> {
    let above = match path.split_last() {
        Some((_, above)) if !above.is_empty() => STANDS.get(ctx, &join(above))?,
        _ => None,
    };
    let above = above.map_or(0, |row| row.since);
    Ok(TOUCHED
        .get(ctx, &join(path))?
        .map_or(above, |seq| seq.max(above)))
}
