//! Reading a node at a path, and the copy-on-write edit a commit applies: only the directories on
//! a touched path are opened and written back, each on its path's lines, and a moved or new node is
//! put on the lines it starts there. A node's creator and write list sit beside it in its parent.
use std::collections::BTreeMap;

use ::program::{
    AccountNumber, BlobId, Error, ExecCtx, QueryCtx, already_exists, invalid, not_found,
    wrong_state,
};

use crate::Node;
use crate::lines;
use crate::objects::{
    Access, At, FILE, TREE, Tree, Trees, body, decoded, put_file, put_on, tree, tree_at,
};
use crate::paths::{Roots, join};

pub(crate) fn node_at(
    ctx: &QueryCtx,
    root: &BlobId,
    segments: &[String],
    at: At,
) -> Result<Option<Node>, Error> {
    let mut dir = *root;
    for (depth, name) in segments.iter().enumerate() {
        let Some(node) = tree_at(ctx, &dir, at)?.entries.remove(name) else {
            return Ok(None);
        };
        let last = depth + 1 == segments.len();
        if last {
            return Ok(Some(node));
        }
        let Node::Dir { tree, .. } = node else {
            return Ok(None);
        };
        dir = tree;
    }
    Ok(None)
}

pub(crate) const SYMLINKS_FOLLOWED_AT_MOST: usize = 40;

pub(crate) enum Followed {
    Reached { path: Vec<String>, node: Node },
    Dangling { path: Vec<String>, target: String },
    Missing,
}

enum Reach {
    Reached(Node),
    Missing,
    Linked { depth: usize, target: String },
}

pub(crate) fn follow(
    trees: &Trees,
    root: &BlobId,
    segments: &[String],
    at: At,
) -> Result<Followed, Error> {
    let mut path = segments.to_vec();
    let mut last_link = None;
    let mut links_followed = 0;
    loop {
        let (depth, target) = match reach(trees, root, &path, at)? {
            Reach::Reached(node) => return Ok(Followed::Reached { path, node }),
            Reach::Missing => {
                return Ok(match last_link {
                    Some((path, target)) => Followed::Dangling { path, target },
                    None => Followed::Missing,
                });
            }
            Reach::Linked { depth, target } => (depth, target),
        };
        if links_followed == SYMLINKS_FOLLOWED_AT_MOST {
            return Err(invalid(format!(
                "{} passes through more than {SYMLINKS_FOLLOWED_AT_MOST} symlinks",
                join(segments)
            )));
        }
        links_followed += 1;
        let link_is_the_last_segment = depth + 1 == path.len();
        if link_is_the_last_segment {
            last_link = Some((path.clone(), target.clone()));
        }
        let mut next = linked(&path[..depth], &target);
        next.extend_from_slice(&path[depth + 1..]);
        path = next;
    }
}

fn reach(trees: &Trees, root: &BlobId, path: &[String], at: At) -> Result<Reach, Error> {
    let mut dir = *root;
    for (depth, name) in path.iter().enumerate() {
        let Some(node) = trees.at(&dir, at)?.entries.get(name).cloned() else {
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
    let entries = trees.at(root, at)?.entries.len() as u64;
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

/// What stands at a path and is held on lines of its own, as a symlink is not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stands {
    File,
    Folder,
}

impl Stands {
    fn of(node: &Node) -> Option<Stands> {
        match node {
            Node::File { .. } => Some(Stands::File),
            Node::Dir { .. } => Some(Stands::Folder),
            Node::Symlink { .. } => None,
        }
    }
}

/// What a change took from its path, on the lines it was held on there.
pub(crate) struct Left {
    pub(crate) lines: Vec<u8>,
    pub(crate) node: Node,
}

enum Slot {
    Kept(Node),
    Open(Dir),
}

impl Slot {
    fn stands(&self) -> Option<Stands> {
        match self {
            Slot::Kept(node) => Stands::of(node),
            Slot::Open(_) => Some(Stands::Folder),
        }
    }
}

struct Dir {
    children: BTreeMap<String, Slot>,
    access: BTreeMap<String, Access>,
    lines: Vec<u8>,
}

impl Dir {
    fn empty_on(lines: Vec<u8>) -> Dir {
        Dir {
            children: BTreeMap::new(),
            access: BTreeMap::new(),
            lines,
        }
    }
}

enum Walk<'e> {
    Edited(&'e Slot),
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

    fn stands(&self) -> Option<Stands> {
        match self {
            Walk::Edited(slot) => slot.stands(),
            Walk::Stored(_) => Some(Stands::Folder),
            Walk::Leaf(node) => Stands::of(node),
            Walk::Gone => None,
        }
    }

    fn within(&self, ctx: &QueryCtx) -> Result<BTreeMap<String, Walk<'e>>, Error> {
        let id = match *self {
            Walk::Edited(Slot::Open(dir)) => {
                let children = dir.children.iter();
                return Ok(children
                    .map(|(name, slot)| (name.clone(), Walk::Edited(slot)))
                    .collect());
            }
            Walk::Edited(Slot::Kept(Node::Dir { tree, .. })) => *tree,
            Walk::Stored(tree) => tree,
            Walk::Edited(Slot::Kept(Node::File { .. } | Node::Symlink { .. }))
            | Walk::Leaf(_)
            | Walk::Gone => return Ok(BTreeMap::new()),
        };
        let entries = tree(ctx, &id)?.entries.into_iter();
        Ok(entries.map(|(name, node)| (name, Walk::of(node))).collect())
    }
}

pub(crate) struct TreeEdit {
    root: Slot,
    made: Vec<Vec<String>>,
}

impl TreeEdit {
    pub(crate) fn over(root: Option<BlobId>) -> TreeEdit {
        let root = match root {
            Some(tree) => Slot::Kept(Node::Dir { tree, entries: 0 }),
            None => Slot::Open(Dir::empty_on(lines::ROOT.to_vec())),
        };
        TreeEdit {
            root,
            made: Vec::new(),
        }
    }

    pub(crate) fn access_along(
        &self,
        ctx: &QueryCtx,
        segments: &[String],
    ) -> Result<Vec<Option<Access>>, Error> {
        let mut rows = Vec::with_capacity(segments.len());
        let mut at = Walk::Edited(&self.root);
        for name in segments {
            let (row, next) = self.step(ctx, at, name)?;
            rows.push(row);
            at = next;
        }
        Ok(rows)
    }

    pub(crate) fn holds(&self, ctx: &QueryCtx, segments: &[String]) -> Result<bool, Error> {
        Ok(!matches!(self.reach(ctx, segments)?, Walk::Gone))
    }

    pub(crate) fn file(&self, ctx: &QueryCtx, segments: &[String]) -> Result<Option<Node>, Error> {
        Ok(match self.reach(ctx, segments)? {
            Walk::Edited(Slot::Kept(node @ Node::File { .. })) => Some(node.clone()),
            Walk::Leaf(node @ Node::File { .. }) => Some(node),
            _ => None,
        })
    }

    pub(crate) fn stands(
        &self,
        ctx: &QueryCtx,
        segments: &[String],
    ) -> Result<Option<Stands>, Error> {
        Ok(self.reach(ctx, segments)?.stands())
    }

    pub(crate) fn standing_in(
        &self,
        ctx: &QueryCtx,
        folder: &[String],
    ) -> Result<BTreeMap<String, Stands>, Error> {
        let entries = self.reach(ctx, folder)?.within(ctx)?.into_iter();
        Ok(entries
            .filter_map(|(name, at)| Some((name, at.stands()?)))
            .collect())
    }

    fn reach(&self, ctx: &QueryCtx, segments: &[String]) -> Result<Walk<'_>, Error> {
        let mut at = Walk::Edited(&self.root);
        for name in segments {
            at = self.step(ctx, at, name)?.1;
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
    ) -> Result<&mut Dir, Error> {
        open_dir(&mut self.root, &mut self.made, ctx, dirs, create)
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
        parent.children.insert(name.clone(), Slot::Kept(node));
        created(parent, segments, by, roots);
        Ok(())
    }

    pub(crate) fn mkdir(
        &mut self,
        ctx: &ExecCtx,
        segments: &[String],
        by: Option<AccountNumber>,
        roots: &Roots,
    ) -> Result<(), Error> {
        let (name, dirs) = split(segments)?;
        let parent = self.open(ctx, dirs, Create::Missing(by, roots))?;
        if parent.children.contains_key(name) {
            return Err(already_exists(format!("{} exists", join(segments))));
        }
        let made = Dir::empty_on(lines::start(ctx, &parent.lines, name));
        parent.children.insert(name.clone(), Slot::Open(made));
        created(parent, segments, by, roots);
        Ok(())
    }

    pub(crate) fn take(
        &mut self,
        ctx: &ExecCtx,
        segments: &[String],
    ) -> Result<Option<Left>, Error> {
        let (name, dirs) = split(segments)?;
        let parent = self.open(ctx, dirs, Create::Never)?;
        let Some(slot) = parent.children.remove(name) else {
            return Ok(None);
        };
        let lines = lines::end(ctx, &parent.lines, name)?;
        let node = written(ctx, slot)?;
        Ok(Some(Left { lines, node }))
    }

    pub(crate) fn remove(&mut self, ctx: &ExecCtx, segments: &[String]) -> Result<Left, Error> {
        let Some(left) = self.take(ctx, segments)? else {
            return Err(not_found(format!("nothing is at {}", join(segments))));
        };
        let (name, dirs) = split(segments)?;
        let parent = self.open(ctx, dirs, Create::Never)?;
        parent.access.remove(name);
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
        if !source.children.contains_key(from_name) {
            return Err(gone());
        }
        let target = self.open(ctx, to_dirs, Create::Missing(by, roots))?;
        if target.children.contains_key(to_name) {
            return Err(already_exists(format!("{} exists", join(to))));
        }
        let left = self.take(ctx, from)?.ok_or_else(gone)?;
        let source = self.open(ctx, from_dirs, Create::Never)?;
        let access = source.access.remove(from_name);
        let target = self.open(ctx, to_dirs, Create::Never)?;
        let landed_on = lines::start(ctx, &target.lines, to_name);
        hold(ctx, &left.node, &landed_on)?;
        let moved = Slot::Kept(left.node.clone());
        target.children.insert(to_name.clone(), moved);
        if let Some(access) = access {
            target.access.insert(to_name.clone(), access);
        }
        Ok(left)
    }

    pub(crate) fn build(self, ctx: &ExecCtx) -> Result<(BlobId, u64), Error> {
        match self.root {
            Slot::Kept(Node::Dir { tree: id, .. }) => {
                let entries = tree(ctx, &id)?.entries.len() as u64;
                Ok((id, entries))
            }
            Slot::Kept(other) => Err(::program::corrupt(
                TREE,
                &[],
                format!("the root is a {}", other.kind()),
            )),
            Slot::Open(dir) => write(ctx, dir),
        }
    }

    fn step<'e>(
        &self,
        ctx: &QueryCtx,
        at: Walk<'e>,
        name: &str,
    ) -> Result<(Option<Access>, Walk<'e>), Error> {
        match at {
            Walk::Edited(Slot::Open(dir)) => {
                let next = dir.children.get(name).map_or(Walk::Gone, Walk::Edited);
                Ok((dir.access.get(name).cloned(), next))
            }
            Walk::Edited(Slot::Kept(Node::Dir { tree, .. })) => stored(ctx, *tree, name),
            Walk::Stored(tree) => stored(ctx, tree, name),
            Walk::Edited(Slot::Kept(Node::File { .. } | Node::Symlink { .. }))
            | Walk::Leaf(_)
            | Walk::Gone => Ok((None, Walk::Gone)),
        }
    }
}

/// What stands at the paths of one tree, each folder on the way read once.
pub(crate) struct InTheTree<'a> {
    ctx: &'a QueryCtx,
    tree: &'a TreeEdit,
    folders: BTreeMap<Vec<String>, BTreeMap<String, Walk<'a>>>,
}

impl<'a> InTheTree<'a> {
    pub(crate) fn of(ctx: &'a QueryCtx, tree: &'a TreeEdit) -> Self {
        InTheTree {
            ctx,
            tree,
            folders: BTreeMap::new(),
        }
    }

    pub(crate) fn has_a_file_at(&mut self, path: &[String]) -> Result<bool, Error> {
        Ok(self.at(path)? == Some(Stands::File))
    }

    pub(crate) fn at(&mut self, path: &[String]) -> Result<Option<Stands>, Error> {
        let Some((name, folder)) = path.split_last() else {
            return Ok(None);
        };
        self.read(folder)?;
        let entries = self.folders.get(folder);
        let at = entries.and_then(|entries| entries.get(name));
        Ok(at.and_then(Walk::stands))
    }

    fn read(&mut self, folder: &[String]) -> Result<(), Error> {
        if self.folders.contains_key(folder) {
            return Ok(());
        }
        let entries = match folder.split_last() {
            None => Walk::Edited(&self.tree.root).within(self.ctx)?,
            Some((name, above)) => {
                self.read(above)?;
                let entries = self.folders.get(above);
                match entries.and_then(|entries| entries.get(name)) {
                    Some(at) => at.within(self.ctx)?,
                    None => BTreeMap::new(),
                }
            }
        };
        self.folders.insert(folder.to_vec(), entries);
        Ok(())
    }
}

fn stored<'e>(
    ctx: &QueryCtx,
    dir: BlobId,
    name: &str,
) -> Result<(Option<Access>, Walk<'e>), Error> {
    let mut dir = tree(ctx, &dir)?;
    let next = dir.entries.remove(name).map_or(Walk::Gone, Walk::of);
    Ok((dir.access.remove(name), next))
}

fn hold(ctx: &ExecCtx, node: &Node, on: &[u8]) -> Result<(), Error> {
    match node {
        Node::File { file, .. } => {
            put_file(ctx, body(ctx, FILE, file, At::Head)?, on)?;
        }
        Node::Dir { tree, .. } => {
            let bytes = body(ctx, TREE, tree, At::Head)?;
            let children: Tree = decoded(TREE, tree, &bytes)?;
            put_on(ctx, TREE, bytes, lines::own(on))?;
            for (name, child) in &children.entries {
                hold(ctx, child, &lines::first_named(on, name))?;
            }
        }
        Node::Symlink { .. } => {}
    }
    Ok(())
}

fn created(dir: &mut Dir, segments: &[String], by: Option<AccountNumber>, roots: &Roots) {
    let Some(creator) = by else {
        return;
    };
    let Some(name) = segments.last() else {
        return;
    };
    if roots.is_namespace_root(segments) {
        return;
    }
    dir.access.entry(name.clone()).or_insert(Access {
        creator: Some(creator),
        write: None,
    });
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

fn open<'s>(
    slot: &'s mut Slot,
    ctx: &QueryCtx,
    path: &[String],
    above: &[u8],
) -> Result<&'s mut Dir, Error> {
    if let Slot::Kept(node) = slot {
        let Node::Dir { tree: id, .. } = node else {
            return Err(wrong_state(format!(
                "{} is a {}, not a directory",
                join(path),
                node.kind()
            )));
        };
        let stored = tree(ctx, id)?;
        let children = stored.entries.into_iter();
        *slot = Slot::Open(Dir {
            children: children
                .map(|(name, node)| (name, Slot::Kept(node)))
                .collect(),
            access: stored.access,
            lines: match path.last() {
                Some(name) => lines::child(ctx, above, name)?,
                None => lines::ROOT.to_vec(),
            },
        });
    }
    match slot {
        Slot::Open(dir) => Ok(dir),
        Slot::Kept(_) => unreachable!("a kept directory was opened above"),
    }
}

fn open_dir<'e>(
    root: &'e mut Slot,
    made: &mut Vec<Vec<String>>,
    ctx: &ExecCtx,
    dirs: &[String],
    create: Create<'_>,
) -> Result<&'e mut Dir, Error> {
    let mut dir = open(root, ctx, &[], &[])?;
    for (depth, name) in dirs.iter().enumerate() {
        let path = &dirs[..=depth];
        let missing = !dir.children.contains_key(name);
        if missing {
            let Create::Missing(by, roots) = create else {
                return Err(not_found(format!("no directory {}", join(path))));
            };
            let empty = Dir::empty_on(lines::start(ctx, &dir.lines, name));
            dir.children.insert(name.clone(), Slot::Open(empty));
            created(dir, path, by, roots);
            made.push(path.to_vec());
        }
        let Dir {
            children, lines, ..
        } = dir;
        let slot = children
            .get_mut(name)
            .ok_or_else(|| not_found(format!("no directory {}", join(path))))?;
        dir = open(slot, ctx, path, lines)?;
    }
    Ok(dir)
}

fn written(ctx: &ExecCtx, slot: Slot) -> Result<Node, Error> {
    match slot {
        Slot::Kept(node) => Ok(node),
        Slot::Open(dir) => {
            let (tree, entries) = write(ctx, dir)?;
            Ok(Node::Dir { tree, entries })
        }
    }
}

fn write(ctx: &ExecCtx, dir: Dir) -> Result<(BlobId, u64), Error> {
    let mut entries = BTreeMap::new();
    for (name, slot) in dir.children {
        entries.insert(name, written(ctx, slot)?);
    }
    let count = entries.len() as u64;
    let tree = Tree {
        entries,
        access: dir.access,
    };
    let id = put_on(ctx, TREE, abi::encode(&tree), lines::own(&dir.lines))?;
    Ok((id, count))
}
