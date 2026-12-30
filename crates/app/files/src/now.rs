//! What stands at each path now, by rows that move as that path does and as no other: `stands/` says
//! what a path is, who made it and since which commit, `folder/` which tree a folder has. A question
//! that rests on these is left as it is by a commit elsewhere, where one that begins at the head's root
//! is not. A row beneath a folder that went, or that was made there again, is older than the folder's
//! own and says nothing: `lines.rs` clears it as it lets go what stood there.
use std::collections::BTreeMap;

use ::program::{BlobId, Error, ExecCtx, QueryCtx, corrupt};

use crate::folder::Folder;
use crate::objects::{At, Folders};
use crate::paths::{join, segments};
use crate::state::{FOLDERS, HEAD, STANDS, STANDS_WHOLE, TOUCHED};
use crate::tables::{FolderNow, Standing, Stands};
use crate::tour::{Entry, ROWS_A_RUN, Sealed, entry_past};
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
            let (depth, row) = down(folders, path)?;
            let its_own = row.filter(|_| depth + 1 == path.len());
            return Ok(its_own.map(|Stands { is, creator, .. }| Made { is, creator }));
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

/// The row at the end of the way down a path, and how deep it is: the path's own, or that of the file
/// or link above it which ends the way, or none where nothing stands.
fn down(folders: &Folders, path: &[String]) -> Result<(usize, Option<Stands>), Error> {
    let mut since = 0;
    for depth in 0..path.len() {
        let row = folders.stands(join(&path[..=depth]))?;
        let row = row.filter(|row| row.since >= since);
        match row {
            Some(row) if row.is == Standing::Folder && depth + 1 < path.len() => since = row.since,
            ends_here => return Ok((depth, ends_here)),
        }
    }
    Ok((0, None))
}

pub(crate) fn reach_now(folders: &Folders, path: &[String]) -> Result<Reach, Error> {
    if path.is_empty() {
        return match HEAD.get(folders.ctx())? {
            Some(head) => reach(folders, Tree::Of(head.root, At::Head), path),
            None => Ok(Reach::Missing),
        };
    }
    let (depth, row) = down(folders, path)?;
    let is_its_own = depth + 1 == path.len();
    Ok(match row.map(|row| row.is) {
        Some(Standing::Folder) => Reach::Reached(folder_now(folders.ctx(), join(path))?),
        Some(Standing::File { file, size, exec }) if is_its_own => {
            Reach::Reached(Node::File { file, size, exec })
        }
        Some(Standing::Symlink { target }) => Reach::Linked { depth, target },
        Some(Standing::File { .. }) | None => Reach::Missing,
    })
}

fn folder_now(ctx: &QueryCtx, path: String) -> Result<Node, Error> {
    let FolderNow { tree, entries } = FOLDERS.get(ctx, &path)?.ok_or_else(|| {
        corrupt(
            "folder/",
            path.as_bytes(),
            "a folder stands there and files keeps no tree of it",
        )
    })?;
    Ok(Node::Dir { tree, entries })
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

    /// Keeps it as of the commit `seq`, whose root is `root`: with the trees of the folders it wrote,
    /// and, of a folder it moved, all that came along.
    pub(crate) fn keep(
        self,
        ctx: &ExecCtx,
        seq: u64,
        root: BlobId,
        written: Vec<(Vec<String>, FolderNow)>,
        landed: &[Vec<String>],
    ) -> Result<(), Error> {
        for (path, stands) in self.0 {
            match stands {
                Some(made) => put(ctx, &path, made, seq),
                None => forget(ctx, &path),
            }
        }
        for (path, tree) in written {
            FOLDERS.put(ctx, &join(&path), &tree);
        }
        let folders = Folders::of(ctx);
        for path in landed {
            if let Some(node) = Tree::Of(root, At::Head).node(&folders, path)? {
                keep_beneath(ctx, &folders, path, &node, seq)?;
            }
        }
        Ok(())
    }
}

fn keep_beneath(
    ctx: &ExecCtx,
    folders: &Folders,
    path: &[String],
    node: &Node,
    since: u64,
) -> Result<(), Error> {
    let Node::Dir { tree, .. } = node else {
        return Ok(());
    };
    put_tree(ctx, &join(path), node);
    let folder = folders.at(tree, At::Head)?;
    for entry in folder.nodes() {
        let (name, node) = entry?;
        let beneath = [path, &[name.to_owned()]].concat();
        keep_beneath(ctx, folders, &beneath, &node, since)?;
        let made = Made {
            is: node.into(),
            creator: folder.creator(name)?,
        };
        put(ctx, &join(&beneath), made, since);
    }
    Ok(())
}

fn put(ctx: &ExecCtx, path: &String, Made { is, creator }: Made, since: u64) {
    if is != Standing::Folder {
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
            Some(head) => entry_past(&folders, &head.root, &past, Sealed::Entered)?,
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
        let is = node.into();
        let made = Made { is, creator };
        put(ctx, &join(&path), made, last_named(ctx, &path)?);
        past = path;
    }
    Ok(Some(abi::encode(&past)))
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
