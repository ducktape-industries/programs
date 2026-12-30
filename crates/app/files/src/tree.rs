//! Reading a node at a path, and the copy-on-write edit a commit applies: only the directories on
//! a touched path are opened and written back, each on its path's lines, and a moved or new node is
//! put on the lines it starts there. A node's creator and write list sit beside it in its parent.
use std::collections::BTreeMap;

use ::program::{
    AccountNumber, BlobId, Error, ExecCtx, already_exists, invalid, not_found, wrong_state,
};

use crate::Node;
use crate::folder::{Changes, Folder};
use crate::lines;
use crate::now::{Made, Tree};
use crate::objects::{Access, At, FILE, Folders, body, put_file};
use crate::paths::{Roots, join};
use crate::tables::{FolderNow, Standing};

pub(crate) const SYMLINKS_FOLLOWED_AT_MOST: usize = 40;

pub(crate) enum Followed {
    Reached { path: Vec<String>, node: Node },
    Dangling { path: Vec<String>, target: String },
    Missing,
}

/// Where a path led, and each path that was looked up on the way: it leads there for as long as none
/// of them changes.
pub(crate) struct Way {
    pub(crate) by: Vec<Vec<String>>,
    pub(crate) to: Followed,
}

pub(crate) enum Reach {
    Reached(Node),
    Missing,
    Linked { depth: usize, target: String },
}

pub(crate) fn follow(folders: &Folders, tree: Tree, segments: &[String]) -> Result<Way, Error> {
    let mut path = segments.to_vec();
    let mut by = Vec::new();
    let mut last_link = None;
    loop {
        by.push(path.clone());
        let (depth, target) = match reach(folders, tree, &path)? {
            Reach::Reached(node) => {
                let to = Followed::Reached { path, node };
                return Ok(Way { by, to });
            }
            Reach::Missing => {
                let to = match last_link {
                    Some((path, target)) => Followed::Dangling { path, target },
                    None => Followed::Missing,
                };
                return Ok(Way { by, to });
            }
            Reach::Linked { depth, target } => (depth, target),
        };
        if by.len() > SYMLINKS_FOLLOWED_AT_MOST {
            return Err(invalid(format!(
                "{} passes through more than {SYMLINKS_FOLLOWED_AT_MOST} symlinks",
                join(segments)
            )));
        }
        let link_is_the_last_segment = depth + 1 == path.len();
        if link_is_the_last_segment {
            last_link = Some((path.clone(), target.clone()));
        }
        let mut next = linked(&path[..depth], &target);
        next.extend_from_slice(&path[depth + 1..]);
        path = next;
    }
}

pub(crate) fn reach(folders: &Folders, tree: Tree, path: &[String]) -> Result<Reach, Error> {
    match tree {
        Tree::Now => crate::now::reach_now(folders, path),
        Tree::Of(root, at) => reach_beneath(folders, &root, path, at),
    }
}

fn reach_beneath(
    folders: &Folders,
    root: &BlobId,
    path: &[String],
    at: At,
) -> Result<Reach, Error> {
    let mut dir = *root;
    for (depth, name) in path.iter().enumerate() {
        let Some(node) = folders.at(&dir, at)?.node(name)? else {
            return Ok(Reach::Missing);
        };
        let last = depth + 1 == path.len();
        match node {
            Node::Symlink { target } => return Ok(Reach::Linked { depth, target }),
            Node::Dir { tree, .. } if !last => dir = tree,
            Node::File { .. } if !last => return Ok(Reach::Missing),
            node => return Ok(Reach::Reached(node)),
        }
    }
    let entries = folders.at(root, at)?.count();
    Ok(Reach::Reached(Node::Dir {
        tree: *root,
        entries,
    }))
}

fn linked(folder: &[String], target: &str) -> Vec<String> {
    let mut path = match target.starts_with('/') {
        true => Vec::new(),
        false => folder.to_vec(),
    };
    for segment in target.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                path.pop();
            }
            name => path.push(name.to_owned()),
        }
    }
    path
}

/// What stands at a path, as an index keeps it: a file, or a folder or a link, whose name is all of it.
pub(crate) enum Met {
    File(Node),
    Another,
}

impl Met {
    pub(crate) fn of(node: Node) -> Met {
        match node {
            Node::File { .. } => Met::File(node),
            Node::Dir { .. } | Node::Symlink { .. } => Met::Another,
        }
    }
}

/// What a change took from its path, on the lines it was held on there.
pub(crate) struct Left {
    pub(crate) lines: Vec<u8>,
    pub(crate) node: Node,
}

enum Slot<'a> {
    Kept(Node),
    Open(Dir<'a>),
}

/// A folder being changed: as it is stored, and over that what each name holds now, if anything.
struct Dir<'a> {
    stored: Folder<'a>,
    changed: BTreeMap<String, Option<Slot<'a>>>,
    access: BTreeMap<String, Option<Access>>,
    lines: Vec<u8>,
}

impl<'a> Dir<'a> {
    fn over(stored: Folder<'a>, lines: Vec<u8>) -> Dir<'a> {
        Dir {
            stored,
            changed: BTreeMap::new(),
            access: BTreeMap::new(),
            lines,
        }
    }

    fn at(&self, name: &str) -> Result<Walk<'_>, Error> {
        Ok(match self.changed.get(name) {
            Some(Some(slot)) => Walk::Edited(slot),
            Some(None) => Walk::Gone,
            None => self.stored.node(name)?.map_or(Walk::Gone, Walk::of),
        })
    }

    fn holds(&self, name: &str) -> Result<bool, Error> {
        Ok(!matches!(self.at(name)?, Walk::Gone))
    }

    fn slot(&mut self, name: &str) -> Result<Option<&mut Slot<'a>>, Error> {
        if !self.changed.contains_key(name) {
            let stored = self.stored.node(name)?.map(Slot::Kept);
            self.changed.insert(name.to_owned(), stored);
        }
        Ok(self.changed.get_mut(name).and_then(Option::as_mut))
    }

    fn put(&mut self, name: &str, slot: Slot<'a>) {
        self.changed.insert(name.to_owned(), Some(slot));
    }

    fn take(&mut self, name: &str) -> Result<Option<Slot<'a>>, Error> {
        match self.changed.insert(name.to_owned(), None) {
            Some(changed) => Ok(changed),
            None => Ok(self.stored.node(name)?.map(Slot::Kept)),
        }
    }

    fn access(&self, name: &str) -> Result<Option<Access>, Error> {
        match self.access.get(name) {
            Some(changed) => Ok(changed.clone()),
            None => self.stored.access(name),
        }
    }

    fn give(&mut self, name: &str, access: Option<Access>) {
        self.access.insert(name.to_owned(), access);
    }
}

enum Walk<'e> {
    Edited(&'e Slot<'e>),
    Stored(BlobId),
    Leaf(Node),
    Gone,
}

impl<'e> Walk<'e> {
    fn of(node: Node) -> Walk<'e> {
        match node {
            Node::Dir { tree, .. } => Walk::Stored(tree),
            Node::File { .. } | Node::Symlink { .. } => Walk::Leaf(node),
        }
    }
}

/// The tree an edit made: its root, and each folder beneath it that was written anew.
pub(crate) struct Built {
    pub(crate) root: BlobId,
    pub(crate) folders: Vec<(Vec<String>, FolderNow)>,
}

pub(crate) struct TreeEdit<'a> {
    folders: &'a Folders<'a>,
    root: Slot<'a>,
    made: Vec<Vec<String>>,
}

impl<'a> TreeEdit<'a> {
    pub(crate) fn over(folders: &'a Folders<'a>, root: Option<BlobId>) -> TreeEdit<'a> {
        let root = match root {
            Some(tree) => Slot::Kept(Node::Dir { tree, entries: 0 }),
            None => Slot::Open(Dir::over(folders.empty(), lines::ROOT.to_vec())),
        };
        TreeEdit {
            folders,
            root,
            made: Vec::new(),
        }
    }

    pub(crate) fn holds(&self, segments: &[String]) -> Result<bool, Error> {
        Ok(!matches!(self.reach(segments)?, Walk::Gone))
    }

    pub(crate) fn met(&self, segments: &[String]) -> Result<Option<Met>, Error> {
        Ok(match self.reach(segments)? {
            Walk::Edited(Slot::Kept(node @ Node::File { .. })) => Some(Met::File(node.clone())),
            Walk::Leaf(node @ Node::File { .. }) => Some(Met::File(node)),
            Walk::Gone => None,
            _ => Some(Met::Another),
        })
    }

    pub(crate) fn stands(&self, segments: &[String]) -> Result<Option<Made>, Error> {
        let is = match self.reach(segments)? {
            Walk::Edited(Slot::Open(_)) | Walk::Stored(_) => Standing::Folder,
            Walk::Edited(Slot::Kept(node)) => node.clone().into(),
            Walk::Leaf(node) => node.into(),
            Walk::Gone => return Ok(None),
        };
        let creator = self.creator(segments)?;
        Ok(Some(Made { is, creator }))
    }

    fn creator(&self, segments: &[String]) -> Result<Option<AccountNumber>, Error> {
        let Some((name, above)) = segments.split_last() else {
            return Ok(None);
        };
        let tree = match self.reach(above)? {
            Walk::Edited(Slot::Open(dir)) => {
                return Ok(dir.access(name)?.and_then(|access| access.creator));
            }
            Walk::Edited(Slot::Kept(Node::Dir { tree, .. })) => *tree,
            Walk::Stored(tree) => tree,
            Walk::Edited(Slot::Kept(Node::File { .. } | Node::Symlink { .. }))
            | Walk::Leaf(_)
            | Walk::Gone => return Ok(None),
        };
        self.folders.at(&tree, At::Head)?.creator(name)
    }

    pub(crate) fn has_a_file_at(&self, segments: &[String]) -> Result<bool, Error> {
        Ok(matches!(self.met(segments)?, Some(Met::File(_))))
    }

    fn reach(&self, segments: &[String]) -> Result<Walk<'_>, Error> {
        let mut at = Walk::Edited(&self.root);
        for name in segments {
            at = self.step(at, name)?;
        }
        Ok(at)
    }

    pub(crate) fn made(&mut self) -> Vec<Vec<String>> {
        std::mem::take(&mut self.made)
    }

    fn open(
        &mut self,
        ctx: &ExecCtx,
        dirs: &[String],
        create: Create<'_>,
    ) -> Result<&mut Dir<'a>, Error> {
        let opening = Opening {
            ctx,
            folders: self.folders,
            create,
        };
        open_dir(&mut self.root, &mut self.made, &opening, dirs)
    }

    pub(crate) fn place(
        &mut self,
        ctx: &ExecCtx,
        segments: &[String],
        by: Option<AccountNumber>,
        roots: &Roots,
    ) -> Result<Vec<u8>, Error> {
        let (name, dirs) = split(segments)?;
        let parent = self.open(ctx, dirs, Create::Missing(by, roots))?;
        Ok(lines::start(ctx, &parent.lines, name))
    }

    pub(crate) fn put(
        &mut self,
        ctx: &ExecCtx,
        segments: &[String],
        node: Node,
        by: Option<AccountNumber>,
        roots: &Roots,
    ) -> Result<(), Error> {
        let (name, dirs) = split(segments)?;
        let parent = self.open(ctx, dirs, Create::Missing(by, roots))?;
        parent.put(name, Slot::Kept(node));
        created(parent, segments, by, roots)
    }

    pub(crate) fn mkdir(
        &mut self,
        ctx: &ExecCtx,
        segments: &[String],
        by: Option<AccountNumber>,
        roots: &Roots,
    ) -> Result<(), Error> {
        let (name, dirs) = split(segments)?;
        let nothing = self.folders.empty();
        let parent = self.open(ctx, dirs, Create::Missing(by, roots))?;
        if parent.holds(name)? {
            return Err(already_exists(format!("{} exists", join(segments))));
        }
        let made = Dir::over(nothing, lines::start(ctx, &parent.lines, name));
        parent.put(name, Slot::Open(made));
        created(parent, segments, by, roots)
    }

    pub(crate) fn take(
        &mut self,
        ctx: &ExecCtx,
        segments: &[String],
    ) -> Result<Option<Left>, Error> {
        let (name, dirs) = split(segments)?;
        let parent = self.open(ctx, dirs, Create::Never)?;
        let Some(slot) = parent.take(name)? else {
            return Ok(None);
        };
        let lines = lines::end(ctx, &parent.lines, name)?;
        let node = written(ctx, slot, segments, &mut Vec::new())?;
        Ok(Some(Left { lines, node }))
    }

    pub(crate) fn remove(&mut self, ctx: &ExecCtx, segments: &[String]) -> Result<Left, Error> {
        let Some(left) = self.take(ctx, segments)? else {
            return Err(not_found(format!("nothing is at {}", join(segments))));
        };
        let (name, dirs) = split(segments)?;
        let parent = self.open(ctx, dirs, Create::Never)?;
        parent.give(name, None);
        Ok(left)
    }

    pub(crate) fn rename(
        &mut self,
        ctx: &ExecCtx,
        from: &[String],
        to: &[String],
        by: Option<AccountNumber>,
        roots: &Roots,
    ) -> Result<Left, Error> {
        let (from_name, from_dirs) = split(from)?;
        let (to_name, to_dirs) = split(to)?;
        let into_itself = to.len() >= from.len() && to[..from.len()] == *from;
        if into_itself {
            return Err(invalid(format!(
                "{} cannot move into itself: choose a destination outside that directory",
                join(from)
            )));
        }
        let gone = || not_found(format!("nothing is at {}", join(from)));
        let source = self.open(ctx, from_dirs, Create::Never)?;
        if !source.holds(from_name)? {
            return Err(gone());
        }
        let target = self.open(ctx, to_dirs, Create::Missing(by, roots))?;
        if target.holds(to_name)? {
            return Err(already_exists(format!("{} exists", join(to))));
        }
        let left = self.take(ctx, from)?.ok_or_else(gone)?;
        let source = self.open(ctx, from_dirs, Create::Never)?;
        let access = source.access(from_name)?;
        source.give(from_name, None);
        let target = self.open(ctx, to_dirs, Create::Never)?;
        let landed_on = lines::start(ctx, &target.lines, to_name);
        hold(ctx, &left.node, &landed_on)?;
        target.put(to_name, Slot::Kept(left.node.clone()));
        if access.is_some() {
            target.give(to_name, access);
        }
        Ok(left)
    }

    pub(crate) fn build(self, ctx: &ExecCtx) -> Result<Built, Error> {
        let mut folders = Vec::new();
        let root = match self.root {
            Slot::Kept(Node::Dir { tree, .. }) => Ok(tree),
            Slot::Kept(other) => Err(::program::corrupt(
                crate::page::TREE,
                &[],
                format!("the root is a {}", other.kind()),
            )),
            Slot::Open(dir) => write(ctx, dir, &[], &mut folders).map(|root| root.tree),
        }?;
        Ok(Built { root, folders })
    }

    fn step<'e>(&self, at: Walk<'e>, name: &str) -> Result<Walk<'e>, Error> {
        match at {
            Walk::Edited(Slot::Open(dir)) => dir.at(name),
            Walk::Edited(Slot::Kept(Node::Dir { tree, .. })) => self.stored(tree, name),
            Walk::Stored(tree) => self.stored(&tree, name),
            Walk::Edited(Slot::Kept(Node::File { .. } | Node::Symlink { .. }))
            | Walk::Leaf(_)
            | Walk::Gone => Ok(Walk::Gone),
        }
    }

    fn stored<'e>(&self, dir: &BlobId, name: &str) -> Result<Walk<'e>, Error> {
        let node = self.folders.at(dir, At::Head)?.node(name)?;
        Ok(node.map_or(Walk::Gone, Walk::of))
    }
}

fn hold(ctx: &ExecCtx, node: &Node, on: &[u8]) -> Result<(), Error> {
    match node {
        Node::File { file, .. } => {
            put_file(ctx, body(ctx, FILE, file, At::Head)?, on)?;
        }
        Node::Dir { tree, .. } => {
            let children = Folder::read(ctx, tree, At::Head)?;
            children.hold(ctx, on)?;
            for child in children.nodes() {
                let (name, child) = child?;
                hold(ctx, &child, &lines::first_named(on, name))?;
            }
        }
        Node::Symlink { .. } => {}
    }
    Ok(())
}

fn created(
    dir: &mut Dir,
    segments: &[String],
    by: Option<AccountNumber>,
    roots: &Roots,
) -> Result<(), Error> {
    let Some(creator) = by else {
        return Ok(());
    };
    let Some(name) = segments.last() else {
        return Ok(());
    };
    let is_kept = roots.is_namespace_root(segments) || dir.access(name)?.is_some();
    if !is_kept {
        let access = Access {
            creator: Some(creator),
            write: None,
        };
        dir.give(name, Some(access));
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Create<'r> {
    Missing(Option<AccountNumber>, &'r Roots),
    Never,
}

fn split(segments: &[String]) -> Result<(&String, &[String]), Error> {
    segments.split_last().ok_or_else(|| {
        invalid("the root is not a path a change names: name a path beneath the root")
    })
}

/// What opening the folders on a path takes: where they are read, and who makes one that is missing.
struct Opening<'o, 'a> {
    ctx: &'o ExecCtx,
    folders: &'o Folders<'a>,
    create: Create<'o>,
}

fn open<'s, 'a>(
    slot: &'s mut Slot<'a>,
    opening: &Opening<'_, 'a>,
    path: &[String],
    above: &[u8],
) -> Result<&'s mut Dir<'a>, Error> {
    if let Slot::Kept(node) = slot {
        let Node::Dir { tree, .. } = node else {
            return Err(wrong_state(format!(
                "{} is a {}, not a directory",
                join(path),
                node.kind()
            )));
        };
        let stored = opening.folders.at(tree, At::Head)?;
        let lines = match path.last() {
            Some(name) => lines::child(opening.ctx, above, name)?,
            None => lines::ROOT.to_vec(),
        };
        *slot = Slot::Open(Dir::over(stored, lines));
    }
    match slot {
        Slot::Open(dir) => Ok(dir),
        Slot::Kept(_) => unreachable!("a kept directory was opened above"),
    }
}

fn open_dir<'e, 'a>(
    root: &'e mut Slot<'a>,
    made: &mut Vec<Vec<String>>,
    opening: &Opening<'_, 'a>,
    dirs: &[String],
) -> Result<&'e mut Dir<'a>, Error> {
    let mut dir = open(root, opening, &[], &[])?;
    for (depth, name) in dirs.iter().enumerate() {
        let path = &dirs[..=depth];
        let missing = || not_found(format!("no directory {}", join(path)));
        if !dir.holds(name)? {
            let Create::Missing(by, roots) = opening.create else {
                return Err(missing());
            };
            let lines = lines::start(opening.ctx, &dir.lines, name);
            let empty = Dir::over(opening.folders.empty(), lines);
            dir.put(name, Slot::Open(empty));
            created(dir, path, by, roots)?;
            made.push(path.to_vec());
        }
        let lines = dir.lines.clone();
        let slot = dir.slot(name)?.ok_or_else(missing)?;
        dir = open(slot, opening, path, &lines)?;
    }
    Ok(dir)
}

fn written(
    ctx: &ExecCtx,
    slot: Slot,
    path: &[String],
    folders: &mut Vec<(Vec<String>, FolderNow)>,
) -> Result<Node, Error> {
    match slot {
        Slot::Kept(node) => Ok(node),
        Slot::Open(dir) => {
            let folder = write(ctx, dir, path, folders)?;
            let node = Node::Dir {
                tree: folder.tree,
                entries: folder.entries,
            };
            folders.push((path.to_vec(), folder));
            Ok(node)
        }
    }
}

fn write(
    ctx: &ExecCtx,
    dir: Dir,
    path: &[String],
    folders: &mut Vec<(Vec<String>, FolderNow)>,
) -> Result<FolderNow, Error> {
    let mut changes = Changes {
        access: dir.access,
        ..Changes::default()
    };
    for (name, slot) in dir.changed {
        let at = [path, std::slice::from_ref(&name)].concat();
        let node = slot.map(|slot| written(ctx, slot, &at, folders));
        changes.entries.insert(name, node.transpose()?);
    }
    let (tree, entries) = dir.stored.write(ctx, &dir.lines, changes)?;
    Ok(FolderNow { tree, entries })
}
