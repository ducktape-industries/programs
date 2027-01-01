//! Every read: what stands now by the rows of its path (`now.rs`), a snapshot named by its trees, where
//! an object a newer put let go answers pruned. A list, find or grep ends its page at the last path it
//! reached, and the next goes on there, in whichever snapshot it reads. A diff folds the changes each
//! commit recorded.
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ops::{Bound, RangeInclusive};

use ::program::{BlobId, Error, Party, QueryCtx, corrupt, invalid, not_found, stale};
use files_trait::Record;

use crate::budget::Spent;
use crate::cursor::Walk;
use crate::folder::{Folder, Nodes, Only};
use crate::gate::Owners;
use crate::now::Tree;
use crate::objects::{At, Folders, digest, file_at, read as read_file};
use crate::paths::{Roots, join, segments};
use crate::sight::Sight;
use crate::state::{
    DIFFS, HEAD, HISTORY, RECORDED_FROM, SNAPSHOTS, changed_after, minted, newest_first,
    recorded_since, resolve,
};
use crate::tree::{Followed, follow};
use crate::{
    CHUNK_SIZE, Contents, DiffEntry, DiffKind, EntryInfo, EntryRow, Fold, Hit, Matched, Node,
    PageRequest, PageResponse, PageRows, PatternHit, SnapshotRow,
};

pub(crate) fn head(ctx: &QueryCtx) -> Result<Option<SnapshotRow>, Error> {
    let sight = Sight::of(ctx);
    HEAD.get(ctx)?.map(|head| sight.row(head)).transpose()
}

pub(crate) fn snapshot(ctx: &QueryCtx, id: &BlobId) -> Result<Option<SnapshotRow>, Error> {
    let Ok(digest) = digest(id) else {
        return Ok(None);
    };
    let Some(seq) = SNAPSHOTS.get(ctx, &digest)? else {
        return Ok(None);
    };
    let sight = Sight::of(ctx);
    let row = HISTORY.get(ctx, &newest_first(seq))?;
    row.map(|row| sight.row(row)).transpose()
}

pub(crate) fn history(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<SnapshotRow>, Error> {
    let mut rows = HISTORY.range(ctx, page)?.map(|(_, row)| row);
    rows.items = Sight::of(ctx).rows(rows.items)?;
    Ok(rows)
}

fn age(ctx: &QueryCtx, row: &SnapshotRow) -> Result<At, Error> {
    let head = HEAD.get(ctx)?.map(|head| head.id);
    Ok(match head == Some(row.id) {
        true => At::Head,
        false => At::Older,
    })
}

/// Where a path leads at a snapshot, or now. A snapshot since which nothing on the way changed is
/// read as things stand now, whose objects are the ones that are held.
fn led(
    folders: &Folders,
    at: Option<&SnapshotRow>,
    segments: &[String],
) -> Result<(Followed, At), Error> {
    let ctx = folders.ctx();
    let now = follow(folders, Tree::now(ctx)?, segments);
    let Some(row) = at else {
        return Ok((now?.to, At::Head));
    };
    // links that go round now may have led somewhere at the snapshot
    if let Ok(now) = now
        && unchanged_since(ctx, &now.by, row.seq)?
    {
        return Ok((now.to, At::Head));
    }
    let at = age(ctx, row)?;
    let then = follow(folders, Tree::Of(row.root, at), segments)?;
    Ok((then.to, at))
}

fn unchanged_since(ctx: &QueryCtx, paths: &[Vec<String>], seq: u64) -> Result<bool, Error> {
    if !recorded_since(ctx, seq)? {
        return Ok(false);
    }
    for path in paths {
        if changed_after(ctx, path, seq)?.is_some() {
            return Ok(false);
        }
    }
    Ok(true)
}

fn seen(sight: &Sight, followed: Followed) -> Result<Followed, Error> {
    let hidden = match &followed {
        Followed::Reached { path, .. } | Followed::Dangling { path, .. } => sight.hides(path)?,
        Followed::Missing => false,
    };
    Ok(match hidden {
        true => Followed::Missing,
        false => followed,
    })
}

pub(crate) fn info(ctx: &QueryCtx, path: String, node: Node, at: At) -> Result<EntryInfo, Error> {
    let meta = match &node {
        Node::File { file: id, .. } => file_at(ctx, id, at)?.meta,
        Node::Dir { .. } | Node::Symlink { .. } => BTreeMap::new(),
    };
    Ok(EntryInfo { path, node, meta })
}

pub(crate) fn stat(
    ctx: &QueryCtx,
    path: &str,
    at: Option<&BlobId>,
) -> Result<(Option<BlobId>, Option<EntryInfo>), Error> {
    let segments = segments(path)?;
    let row = resolve(ctx, at)?;
    let named = row.as_ref().filter(|_| at.is_some());
    let entry = stands_at(&Folders::of(ctx), &Sight::of(ctx), named, &segments)?;
    Ok((row.map(|row| row.id), entry))
}

/// What stands at a path now, named by the newest commit that changed anything on the way to it: an
/// answer that no commit elsewhere moves.
pub(crate) fn stands(
    ctx: &QueryCtx,
    path: &str,
) -> Result<(Option<BlobId>, Option<EntryInfo>), Error> {
    let (folders, sight) = (Folders::of(ctx), Sight::of(ctx));
    let way = follow(&folders, Tree::now(ctx)?, &segments(path)?)?;
    for path in &way.by {
        if sight.hides(path)? {
            return Ok((None, None));
        }
    }
    let changed = newest_change(ctx, &way.by)?;
    let entry = entry_of(ctx, way.to, At::Head)?;
    Ok((changed.map(|row| row.id), entry))
}

fn stands_at(
    folders: &Folders,
    sight: &Sight,
    at: Option<&SnapshotRow>,
    segments: &[String],
) -> Result<Option<EntryInfo>, Error> {
    let (followed, at) = led(folders, at, segments)?;
    entry_of(folders.ctx(), seen(sight, followed)?, at)
}

fn entry_of(ctx: &QueryCtx, followed: Followed, at: At) -> Result<Option<EntryInfo>, Error> {
    Ok(match followed {
        Followed::Reached { path: real, node } => Some(info(ctx, join(&real), node, at)?),
        Followed::Dangling { path: link, target } => {
            Some(info(ctx, join(&link), Node::Symlink { target }, at)?)
        }
        Followed::Missing => None,
    })
}

pub(crate) fn entries(ctx: &QueryCtx, paths: &[String]) -> Result<Vec<Option<EntryRow>>, Error> {
    let (folders, sight) = (Folders::of(ctx), Sight::of(ctx));
    (paths.iter())
        .map(|path| {
            let entry = stands_at(&folders, &sight, None, &segments(path)?)?;
            Ok(entry.map(EntryRow::from))
        })
        .collect()
}

/// What stands at a path now, for an answer that names no snapshot.
pub(crate) fn entry_now(ctx: &QueryCtx, path: &str) -> Result<Option<EntryInfo>, Error> {
    stands_at(&Folders::of(ctx), &Sight::of(ctx), None, &segments(path)?)
}

pub(crate) fn list(
    ctx: &QueryCtx,
    path: &str,
    at: Option<&BlobId>,
    page: &PageRequest,
) -> Result<(Option<BlobId>, PageResponse<EntryInfo>), Error> {
    let segments = segments(path)?;
    let row = resolve(ctx, at)?;
    let snapshot = row.as_ref().map(|row| row.id);
    let named = row.as_ref().filter(|_| at.is_some());
    let walk = Walk::open(ctx, page, &("list", &segments))?;
    let listed = listed(ctx, &segments, named, walk, BY_NAME)?;
    Ok((snapshot, listed))
}

/// One run of a listing: its entries stand in the order of their names, each past the last by its
/// `mark`, which its cursors begin with.
struct Run {
    mark: &'static str,
    only: Only,
}

const BY_NAME: &[Run] = &[Run {
    mark: "",
    only: Only::All,
}];

const FOLDERS_FIRST: &[Run] = &[
    Run {
        mark: "0",
        only: Only::Folders,
    },
    Run {
        mark: "1",
        only: Only::NoFolders,
    },
];

fn is_a_folder(node: &Node) -> bool {
    matches!(node, Node::Dir { .. })
}

impl Run {
    fn past<'f>(&self, folder: &'f Folder, cursor: Option<&'f str>) -> Option<Nodes<'f>> {
        let nodes = match cursor {
            Some(cursor) => match cursor.strip_prefix(self.mark) {
                Some(name) => Some(folder.nodes_after(name)),
                None => (cursor < self.mark).then(|| folder.nodes()),
            },
            None => Some(folder.nodes()),
        };
        nodes.map(|nodes| nodes.only(self.only))
    }
}

pub(crate) fn folder(
    ctx: &QueryCtx,
    path: &str,
    page: &PageRequest,
) -> Result<PageRows<EntryRow>, Error> {
    let segments = segments(path)?;
    let walk = Walk::open(ctx, page, &("folder", &segments))?;
    let listed = listed(ctx, &segments, None, walk, BY_NAME)?;
    Ok(rows(listed))
}

pub(crate) fn listing(
    ctx: &QueryCtx,
    path: &str,
    page: &PageRequest,
) -> Result<PageRows<EntryRow>, Error> {
    let segments = segments(path)?;
    let walk = Walk::open(ctx, page, &("listing", &segments))?;
    let listed = listed(ctx, &segments, None, walk, FOLDERS_FIRST)?;
    Ok(rows(listed))
}

pub(crate) fn rows(found: PageResponse<EntryInfo>) -> PageRows<EntryRow> {
    found.map(EntryRow::from).into()
}

fn listed(
    ctx: &QueryCtx,
    segments: &[String],
    at: Option<&SnapshotRow>,
    walk: Walk,
    runs: &[Run],
) -> Result<PageResponse<EntryInfo>, Error> {
    let sight = Sight::of(ctx);
    let folders = Folders::of(ctx);
    let Some((real, dir, at)) = opened(&folders, segments, at, &sight)? else {
        return Ok(walk.page(Vec::new(), None));
    };
    let folder = folders.at(&dir, at)?;
    let mut items = Vec::new();
    let mut last = None;
    for run in runs {
        for entry in run
            .past(&folder, walk.after.as_deref())
            .into_iter()
            .flatten()
        {
            let (name, node) = entry?;
            let mut child = real.clone();
            child.push(name.to_owned());
            let path = join(&child);
            if is_a_folder(&node) && sight.hides_folder(&path)? {
                continue;
            }
            if items.len() == walk.limit {
                return Ok(walk.page(items, last));
            }
            items.push(info(ctx, path, node, at)?);
            last = Some(format!("{}{name}", run.mark));
        }
    }
    Ok(walk.page(items, None))
}

pub(crate) fn opened(
    folders: &Folders,
    segments: &[String],
    at: Option<&SnapshotRow>,
    sight: &Sight,
) -> Result<Option<(Vec<String>, BlobId, At)>, Error> {
    let (followed, at) = led(folders, at, segments)?;
    let found = match followed {
        Followed::Reached {
            path: real,
            node: Node::Dir { tree, .. },
        } => Some((real, tree, at)),
        Followed::Reached { node, .. } => {
            return Err(invalid(format!(
                "{} is a {}, not a directory",
                join(segments),
                node.kind()
            )));
        }
        Followed::Dangling { .. } | Followed::Missing => None,
    };
    let is_shown = match &found {
        Some((real, ..)) => !sight.hides(real)?,
        None => false,
    };
    if is_shown {
        return Ok(found);
    }
    let empty_root_is_listable =
        segments.is_empty() || Roots::read(folders.ctx())?.is_namespace_root(segments);
    match empty_root_is_listable {
        true => Ok(None),
        false => Err(not_found(format!("no directory {}", join(segments)))),
    }
}

pub(crate) const NO_PATH_OF_FILES: &str = "Only files and folders have a path here: what people call by this name may be a repository, a page or a room, which the program that keeps it finds";

pub(crate) fn read(
    ctx: &QueryCtx,
    path: &str,
    at: Option<&BlobId>,
    offset: u64,
    len: u64,
) -> Result<Contents, Error> {
    let segments = segments(path)?;
    let named = at.map(|id| minted(ctx, id)).transpose()?;
    let (followed, at) = led(&Folders::of(ctx), named.as_ref(), &segments)?;
    let (size, bytes) = match seen(&Sight::of(ctx), followed)? {
        Followed::Reached {
            node: Node::File { file: id, size, .. },
            ..
        } => (size, read_file(ctx, &file_at(ctx, &id, at)?, offset, len)?),
        Followed::Reached { .. } => {
            return Err(invalid(format!("{path} is a directory, not a file")));
        }
        Followed::Dangling { path: link, target } => {
            return Err(not_found(format!(
                "nothing is at {path}: the symlink {} points at {target}, where nothing is",
                join(&link)
            )));
        }
        Followed::Missing => {
            return Err(not_found(format!(
                "nothing is at {path}. {NO_PATH_OF_FILES}"
            )));
        }
    };
    let row = match named {
        Some(row) => row,
        None => HEAD
            .get(ctx)?
            .ok_or_else(|| corrupt("head", &[], "a file stands there and no commit made it"))?,
    };
    let eof = offset.saturating_add(bytes.len() as u64) >= size;
    Ok(Contents {
        snapshot: row.id,
        size,
        offset,
        bytes,
        eof,
    })
}

fn may_hold(dir: &str, prefix: &str) -> bool {
    dir.starts_with(prefix) || prefix.starts_with(dir)
}

fn after(path: &str, cursor: Option<&str>) -> bool {
    cursor.is_none_or(|cursor| path.split('/').cmp(cursor.split('/')) == Ordering::Greater)
}

fn reaches_past(dir: &str, cursor: Option<&str>) -> bool {
    let Some(cursor) = cursor else {
        return true;
    };
    for (ours, theirs) in dir.split('/').zip(cursor.split('/')) {
        match ours.cmp(theirs) {
            Ordering::Less => return false,
            Ordering::Greater => return true,
            Ordering::Equal => {}
        }
    }
    true
}

fn through_links(ctx: &QueryCtx, root: &BlobId, prefix: &str, at: At) -> Result<String, Error> {
    let Some((folders, last)) = prefix
        .strip_prefix('/')
        .and_then(|rest| rest.rsplit_once('/'))
    else {
        return Ok(prefix.to_owned());
    };
    let folders: Vec<String> = folders.split('/').map(str::to_owned).collect();
    let Followed::Reached {
        path: mut real,
        node: Node::Dir { .. },
    } = follow(&Folders::of(ctx), Tree::Of(*root, at), &folders)?.to
    else {
        return Ok(prefix.to_owned());
    };
    real.push(last.to_owned());
    Ok(join(&real))
}

/// The names in the folder at `base` under which a walk of the paths past a cursor that start with a
/// prefix may still find one: the walk begins at the first of them and ends past the last.
struct Under<'w> {
    from: &'w str,
    start_with: &'w str,
    whole: bool,
}

impl<'w> Under<'w> {
    fn of(base: &str, prefix: &'w str, cursor: Option<&'w str>) -> Under<'w> {
        let below = |path: &'w str| {
            let beneath = path.strip_prefix(base)?.strip_prefix('/')?;
            Some(match beneath.split_once('/') {
                Some((name, _)) => (name, true),
                None => (beneath, false),
            })
        };
        let (start_with, whole) = below(prefix).unwrap_or_default();
        let (reached, _) = cursor.and_then(below).unwrap_or_default();
        Under {
            from: start_with.max(reached),
            start_with,
            whole,
        }
    }

    fn holds(&self, name: &str) -> bool {
        match self.whole {
            true => name == self.start_with,
            false => name.starts_with(self.start_with),
        }
    }
}

struct Finding<'a> {
    sight: &'a Sight<'a>,
    prefix: &'a str,
    after: Option<&'a str>,
    limit: usize,
    at: At,
    found: Vec<EntryInfo>,
    more: bool,
}

pub(crate) fn find(
    ctx: &QueryCtx,
    prefix: &str,
    at: Option<&BlobId>,
    page: &PageRequest,
) -> Result<(Option<BlobId>, PageResponse<EntryInfo>), Error> {
    let row = resolve(ctx, at)?;
    let snapshot = row.as_ref().map(|row| row.id);
    let walk = Walk::open(ctx, page, &("find", prefix))?;
    let Some(row) = row else {
        return Ok((snapshot, walk.page(Vec::new(), None)));
    };
    let at = age(ctx, &row)?;
    let prefix = through_links(ctx, &row.root, prefix, at)?;
    let sight = Sight::of(ctx);
    let mut finding = Finding {
        sight: &sight,
        prefix: &prefix,
        after: walk.after.as_deref(),
        limit: walk.limit,
        at,
        found: Vec::new(),
        more: false,
    };
    find_in(ctx, &row.root, "", &mut finding)?;
    let next = match finding.more {
        true => finding.found.last().map(|entry| entry.path.clone()),
        false => None,
    };
    Ok((snapshot, walk.page(finding.found, next)))
}

fn find_in(ctx: &QueryCtx, dir: &BlobId, base: &str, finding: &mut Finding) -> Result<(), Error> {
    let folder = Folder::read(ctx, dir, finding.at)?;
    let under = Under::of(base, finding.prefix, finding.after);
    for entry in folder.nodes_from(under.from) {
        let (name, node) = entry?;
        let ends_here = finding.more || !under.holds(name);
        if ends_here {
            return Ok(());
        }
        let path = format!("{base}/{name}");
        if matches!(node, Node::Dir { .. }) && finding.sight.hides_folder(&path)? {
            continue;
        }
        let hit = path.starts_with(finding.prefix) && after(&path, finding.after);
        if hit {
            if finding.found.len() == finding.limit {
                finding.more = true;
                return Ok(());
            }
            finding
                .found
                .push(info(ctx, path.clone(), node.clone(), finding.at)?);
        }
        let Node::Dir { tree: child, .. } = node else {
            continue;
        };
        let worth_descending =
            may_hold(&path, finding.prefix) && reaches_past(&path, finding.after);
        if worth_descending {
            find_in(ctx, &child, &path, finding)?;
        }
    }
    Ok(())
}

pub(crate) const GREP_BYTES: u64 = CHUNK_SIZE;

#[derive(Clone, Copy)]
struct Place {
    offset: u64,
    line: u64,
}

const START: Place = Place { offset: 0, line: 1 };

struct Inside<'a> {
    file: &'a str,
    place: Place,
}

struct Grepping<'a> {
    sight: &'a Sight<'a>,
    spans: crate::grep::Spans<Place>,
    prefix: &'a str,
    after: Option<&'a str>,
    inside: Option<Inside<'a>>,
    file: String,
    limit: usize,
    at: At,
    shape: Shape,
    hits: Vec<PatternHit>,
    matched: Vec<Matched>,
    counted: u64,
    read: u64,
    budget: Spent,
    next: Option<String>,
    done: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Lines,
    Files,
    Count,
}

impl Grepping<'_> {
    fn answered(&self) -> usize {
        match self.shape {
            Shape::Lines => self.hits.len(),
            Shape::Files | Shape::Count => self.matched.len(),
        }
    }

    fn spent(&self) -> bool {
        self.read >= GREP_BYTES || self.answered() >= self.limit || !self.budget.affords_a_file()
    }

    fn settled(&self) -> bool {
        self.done || (self.shape == Shape::Files && self.counted > 0)
    }

    fn close(&mut self, path: &str) {
        if self.counted == 0 {
            return;
        }
        let hits = (self.shape == Shape::Count).then_some(self.counted);
        self.matched.push(Matched {
            path: path.to_owned(),
            hits,
        });
        self.counted = 0;
    }

    fn start_of(&self, path: &str, file: &BlobId) -> Option<Place> {
        if !path.starts_with(self.prefix) {
            return None;
        }
        if after(path, self.after) {
            return Some(START);
        }
        let inside = self.inside.as_ref().filter(|_| self.after == Some(path))?;
        match inside.file == abi::hex(file.digest()) {
            true => Some(inside.place),
            false => Some(START),
        }
    }

    fn stop(&mut self, path: &str, place: Place) {
        let Place { offset, line } = place;
        self.next = Some(format!("{path}\0{offset}\0{line}\0{}", self.file));
        self.done = true;
    }

    fn stop_at(&mut self, path: String) {
        self.next = Some(path);
        self.done = true;
    }
}

fn resumed(cursor: Option<&str>) -> Result<(Option<&str>, Option<Inside<'_>>), Error> {
    let Some(cursor) = cursor else {
        return Ok((None, None));
    };
    let unread = || invalid("a grep cursor does not decode");
    let mut parts = cursor.split('\0');
    let path = parts.next().unwrap_or(cursor);
    let inside = match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (None, None, None, None) => None,
        (Some(offset), Some(line), Some(file), None) => Some(Inside {
            file,
            place: Place {
                offset: offset.parse().map_err(|_| unread())?,
                line: line.parse().map_err(|_| unread())?,
            },
        }),
        _ => return Err(unread()),
    };
    Ok((Some(path), inside))
}

pub(crate) fn grep(
    ctx: &QueryCtx,
    pattern: &str,
    prefix: &str,
    at: Option<&BlobId>,
    page: &PageRequest,
) -> Result<(Option<BlobId>, PageResponse<Hit>), Error> {
    let patterns = [pattern.to_owned()];
    sought(&patterns)?;
    let row = resolve(ctx, at)?;
    let snapshot = row.as_ref().map(|row| row.id);
    let walk = Walk::open(ctx, page, &("grep", pattern, prefix))?;
    let found = search(
        ctx,
        &patterns,
        Fold::Exact,
        prefix,
        row,
        Shape::Lines,
        &walk,
    )?;
    let hits = walk.page(found.hits, found.next).map(|hit| Hit {
        path: hit.path,
        line: hit.line,
        text: hit.text,
    });
    Ok((snapshot, hits))
}

pub(crate) fn grep_any(
    ctx: &QueryCtx,
    patterns: &[String],
    fold: Fold,
    prefix: &str,
    at: Option<&BlobId>,
    page: &PageRequest,
) -> Result<(Option<BlobId>, PageResponse<PatternHit>), Error> {
    sought(patterns)?;
    let row = resolve(ctx, at)?;
    let snapshot = row.as_ref().map(|row| row.id);
    let walk = Walk::open(ctx, page, &("grep-any", patterns, fold, prefix))?;
    let found = search(ctx, patterns, fold, prefix, row, Shape::Lines, &walk)?;
    Ok((snapshot, walk.page(found.hits, found.next)))
}

pub(crate) fn grep_files(
    ctx: &QueryCtx,
    patterns: &[String],
    fold: Fold,
    prefix: &str,
    at: Option<&BlobId>,
    count: bool,
    page: &PageRequest,
) -> Result<(Option<BlobId>, PageResponse<Matched>), Error> {
    sought(patterns)?;
    let row = resolve(ctx, at)?;
    let snapshot = row.as_ref().map(|row| row.id);
    let scope = ("grep-files", patterns, fold, prefix, count);
    let walk = Walk::open(ctx, page, &scope)?;
    let shape = match count {
        true => Shape::Count,
        false => Shape::Files,
    };
    let found = search(ctx, patterns, fold, prefix, row, shape, &walk)?;
    Ok((snapshot, walk.page(found.matched, found.next)))
}

fn sought(patterns: &[String]) -> Result<(), Error> {
    if patterns.is_empty() {
        return Err(invalid("a grep looks for at least one pattern"));
    }
    match patterns.iter().any(String::is_empty) {
        true => Err(invalid("a pattern is not empty")),
        false => Ok(()),
    }
}

struct Searched {
    hits: Vec<PatternHit>,
    matched: Vec<Matched>,
    next: Option<String>,
}

fn search(
    ctx: &QueryCtx,
    patterns: &[String],
    fold: Fold,
    prefix: &str,
    row: Option<SnapshotRow>,
    shape: Shape,
    walk: &Walk,
) -> Result<Searched, Error> {
    let Some(row) = row else {
        return Ok(Searched {
            hits: Vec::new(),
            matched: Vec::new(),
            next: None,
        });
    };
    let (after, inside) = resumed(walk.after.as_deref())?;
    let at = age(ctx, &row)?;
    let prefix = through_links(ctx, &row.root, prefix, at)?;
    let sight = Sight::of(ctx);
    let mut grepping = Grepping {
        sight: &sight,
        spans: crate::grep::Spans::new(patterns, fold)?,
        prefix: &prefix,
        after,
        inside,
        file: String::new(),
        limit: walk.limit,
        at,
        shape,
        hits: Vec::new(),
        matched: Vec::new(),
        counted: 0,
        read: 0,
        budget: Spent::nothing(),
        next: None,
        done: false,
    };
    grep_in(ctx, &row.root, "", &mut grepping)?;
    Ok(Searched {
        hits: grepping.hits,
        matched: grepping.matched,
        next: grepping.next,
    })
}

fn grep_in(ctx: &QueryCtx, dir: &BlobId, base: &str, grepping: &mut Grepping) -> Result<(), Error> {
    let folder = Folder::read(ctx, dir, grepping.at)?;
    grepping.budget.folder();
    let under = Under::of(base, grepping.prefix, grepping.after);
    for entry in folder.nodes_from(under.from) {
        let (name, node) = entry?;
        let ends_here = grepping.done || !under.holds(name);
        if ends_here {
            return Ok(());
        }
        grepping.budget.entry();
        let path = format!("{base}/{name}");
        match node {
            Node::File { file: id, size, .. } => {
                if let Some(from) = grepping.start_of(&path, &id) {
                    grep_file(ctx, path, &id, size, from, grepping)?;
                }
            }
            Node::Symlink { .. } => {
                if grepping.budget.is_all() {
                    grepping.stop_at(path);
                }
            }
            Node::Dir {
                tree: child,
                entries,
            } => {
                let worth_descending =
                    may_hold(&path, grepping.prefix) && reaches_past(&path, grepping.after);
                let enters = worth_descending && !grepping.sight.hides_folder(&path)?;
                if !enters {
                    if grepping.budget.is_all() {
                        grepping.stop_at(path);
                    }
                    continue;
                }
                if !grepping.budget.affords_a_folder(entries) {
                    grepping.stop_at(path);
                    return Ok(());
                }
                if after(&path, grepping.after) {
                    grepping.budget.moved();
                }
                grep_in(ctx, &child, &path, grepping)?;
            }
        }
    }
    Ok(())
}

fn grep_file(
    ctx: &QueryCtx,
    path: String,
    id: &BlobId,
    size: u64,
    from: Place,
    grepping: &mut Grepping,
) -> Result<(), Error> {
    grepping.file = abi::hex(id.digest());
    if grepping.spent() {
        grepping.stop(&path, from);
        return Ok(());
    }
    grepping.budget.file();
    let file = file_at(ctx, id, grepping.at)?;
    let mut reading = Reading {
        from: from.offset,
        recent: VecDeque::new(),
        carried: Vec::new(),
        line: from.line,
    };
    let mut at = from.offset;
    while at < size {
        let resume = reading.resume(at);
        let stops = grepping.spent() && resume.offset > from.offset;
        if stops {
            grepping.close(&path);
            grepping.stop(&path, resume);
            return Ok(());
        }
        let take = (size - at).min(CHUNK_SIZE - at % CHUNK_SIZE);
        let piece = read_file(ctx, &file, at, take)?;
        grepping.read += take;
        at += take;
        reading.carried.extend_from_slice(&piece);
        reading.lines(&path, at, grepping);
        if grepping.settled() {
            break;
        }
    }
    reading.last(&path, at, grepping);
    grepping.close(&path);
    grepping.budget.moved();
    Ok(())
}

struct Reading {
    from: u64,
    recent: VecDeque<Place>,
    carried: Vec<u8>,
    line: u64,
}

impl Reading {
    fn resume(&self, at: u64) -> Place {
        let partial = Place {
            offset: at - self.carried.len() as u64,
            line: self.line,
        };
        self.recent.front().copied().unwrap_or(partial)
    }

    fn lines(&mut self, path: &str, at: u64, grepping: &mut Grepping) {
        let carried = std::mem::take(&mut self.carried);
        let mut offset = at - carried.len() as u64;
        let mut rest = carried.as_slice();
        while let Some(end) = rest.iter().position(|&byte| byte == b'\n') {
            if grepping.settled() {
                return;
            }
            let place = self.resume(offset);
            let ends_here = grepping.budget.is_all() && place.offset > self.from;
            if ends_here {
                grepping.stop(path, place);
                return;
            }
            self.see(path, offset, &rest[..end], grepping);
            offset += end as u64 + 1;
            rest = &rest[end + 1..];
        }
        self.carried = rest.to_vec();
    }

    fn last(&mut self, path: &str, at: u64, grepping: &mut Grepping) {
        let carried = std::mem::take(&mut self.carried);
        self.see(path, at - carried.len() as u64, &carried, grepping);
        let found = grepping.spans.gap();
        record(path, found, grepping);
    }

    fn see(&mut self, path: &str, offset: u64, bytes: &[u8], grepping: &mut Grepping) {
        let place = Place {
            offset,
            line: self.line,
        };
        self.line += 1;
        grepping.budget.line(bytes.len(), &grepping.spans);
        let kept = grepping.spans.kept();
        if kept > 0 {
            self.recent.push_back(place);
            if self.recent.len() > kept {
                self.recent.pop_front();
            }
        }
        let text = String::from_utf8_lossy(bytes);
        let found = grepping.spans.line(place, &text);
        record(path, found, grepping);
    }
}

fn record(path: &str, found: Vec<crate::grep::Match<Place>>, grepping: &mut Grepping) {
    for each in found {
        if grepping.done {
            return;
        }
        let place = each.at;
        let full = match grepping.shape {
            Shape::Lines => {
                let same_line = grepping
                    .hits
                    .last()
                    .is_some_and(|last| last.path == path && last.line == place.line);
                grepping.hits.len() >= grepping.limit && !same_line
            }
            Shape::Files | Shape::Count => {
                grepping.counted == 0 && grepping.matched.len() >= grepping.limit
            }
        };
        if full {
            grepping.stop(path, place);
            return;
        }
        match grepping.shape {
            Shape::Lines => grepping.hits.push(PatternHit {
                path: path.to_owned(),
                line: place.line,
                text: each.text,
                patterns: each.patterns,
            }),
            Shape::Files | Shape::Count => grepping.counted += 1,
        }
    }
}

pub(crate) fn diff(
    ctx: &QueryCtx,
    from: &BlobId,
    to: &BlobId,
    prefix: &str,
) -> Result<Vec<DiffEntry>, Error> {
    let entries = diffed(ctx, from, to, prefix)?;
    in_sight(ctx, entries)
}

fn in_sight(ctx: &QueryCtx, entries: Vec<DiffEntry>) -> Result<Vec<DiffEntry>, Error> {
    let sight = Sight::of(ctx);
    let mut seen = Vec::new();
    for entry in entries {
        if !sight.hides(&segments(&entry.path)?)? {
            seen.push(entry);
        }
    }
    Ok(seen)
}

pub(crate) fn changes(
    ctx: &QueryCtx,
    from: &BlobId,
    to: &BlobId,
    prefix: &str,
    page: &PageRequest,
) -> Result<PageRows<DiffEntry>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&("changes", from, to, prefix)))?;
    let (from, to) = (minted(ctx, from)?.seq, minted(ctx, to)?.seq);
    let back = from > to;
    let (older, newer) = (from.min(to), from.max(to));
    if !recorded_since(ctx, older)? {
        return Err(stale(OLDER_THAN_RECORDED));
    }
    let read = match listing.after() {
        Some(at) => Some(abi::decode::<u64>(at).map_err(|_| invalid("not a cursor of Changes"))?),
        None => None,
    };
    let more = listing.limit() - 1;
    let (first, last) = match back {
        false => {
            let first = read.unwrap_or(older) + 1;
            (first, first.saturating_add(more).min(newer))
        }
        true => {
            let last = read.map_or(newer, |at| at - 1);
            (last.saturating_sub(more).max(older + 1), last)
        }
    };
    let entries = in_sight(ctx, folded(ctx, first..=last, back, prefix)?)?;
    let next = match back {
        false => (last < newer).then_some(last),
        true => (first > older + 1).then_some(first),
    };
    let next = next.map(|at| abi::encode(&at));
    Ok(listing.page(entries, next).into())
}

const OLDER_THAN_RECORDED: &str = "the snapshot is older than the changes files records: read the path again and name the snapshot that answers";

pub(crate) fn changed_since(
    ctx: &QueryCtx,
    path: &str,
    snapshot: &BlobId,
) -> Result<Option<SnapshotRow>, Error> {
    let path = segments(path)?;
    let since = minted(ctx, snapshot)?.seq;
    let sight = Sight::of(ctx);
    if sight.hides(&path)? {
        return Ok(None);
    }
    if !recorded_since(ctx, since)? {
        let is_the_head = HEAD.get(ctx)?.is_some_and(|head| head.seq == since);
        return match is_the_head {
            true => Ok(None),
            false => Err(stale(OLDER_THAN_RECORDED)),
        };
    }
    let Some((seq, _)) = changed_after(ctx, &path, since)? else {
        return Ok(None);
    };
    sight.row(committed(ctx, seq)?).map(Some)
}

fn last_changed(ctx: &QueryCtx, sight: &Sight, path: &str) -> Result<Option<SnapshotRow>, Error> {
    let path = segments(path)?;
    if sight.hides(&path)? {
        return Ok(None);
    }
    newest_change(ctx, &[path])
}

/// The newest commit that changed any of these paths, or the oldest recorded one where none did.
fn newest_change(ctx: &QueryCtx, paths: &[Vec<String>]) -> Result<Option<SnapshotRow>, Error> {
    let mut newest = RECORDED_FROM.get(ctx)?;
    for path in paths {
        newest = newest.max(changed_after(ctx, path, 0)?.map(|(seq, _)| seq));
    }
    match newest {
        Some(seq) => committed(ctx, seq).map(Some),
        None => HEAD.get(ctx),
    }
}

pub(crate) fn last_change(ctx: &QueryCtx, path: &str) -> Result<Option<SnapshotRow>, Error> {
    let sight = Sight::of(ctx);
    let row = last_changed(ctx, &sight, path)?;
    row.map(|row| sight.row(row)).transpose()
}

pub(crate) fn last_changes(ctx: &QueryCtx, paths: &[String]) -> Result<Vec<Option<BlobId>>, Error> {
    let sight = Sight::of(ctx);
    let id_of = |path: &String| Ok(last_changed(ctx, &sight, path)?.map(|row| row.id));
    paths.iter().map(id_of).collect()
}

/// Who made what stands at each path and when it last changed, and nothing of one that is hidden.
pub(crate) fn records(ctx: &QueryCtx, paths: &[String]) -> Result<Vec<Record>, Error> {
    let (sight, owners) = (Sight::of(ctx), Owners::read(ctx)?);
    let record_of = |path: &String| {
        let path = segments(path)?;
        if sight.hides(&path)? {
            return Ok(Record::default());
        }
        let changed = changed_after(ctx, &path, 0)?;
        let changed = changed.map(|(seq, _)| committed(ctx, seq)).transpose()?;
        Ok(Record {
            maker: match owners.of(&path)? {
                Some(Party::Account(account)) => Some(account),
                Some(Party::Program(_)) | None => None,
            },
            changed_at: changed.map(|row| row.time),
        })
    };
    paths.iter().map(record_of).collect()
}

fn committed(ctx: &QueryCtx, seq: u64) -> Result<SnapshotRow, Error> {
    HISTORY.get(ctx, &newest_first(seq))?.ok_or_else(|| {
        corrupt(
            "changed/",
            &seq.to_be_bytes(),
            "names a commit files keeps no row of",
        )
    })
}

fn diffed(
    ctx: &QueryCtx,
    from: &BlobId,
    to: &BlobId,
    prefix: &str,
) -> Result<Vec<DiffEntry>, Error> {
    let from = minted(ctx, from)?;
    let to = minted(ctx, to)?;
    let (older, newer, flip) = match from.seq <= to.seq {
        true => (&from, &to, false),
        false => (&to, &from, true),
    };
    let recorded = RECORDED_FROM
        .get(ctx)?
        .is_some_and(|first| older.seq + 1 >= first);
    if !recorded {
        let ages = (age(ctx, &from)?, age(ctx, &to)?);
        let mut out = Vec::new();
        diff_trees(ctx, &from.root, &to.root, "", prefix, ages, &mut out)?;
        return Ok(out);
    }
    folded(ctx, older.seq + 1..=newer.seq, flip, prefix)
}

fn folded(
    ctx: &QueryCtx,
    commits: RangeInclusive<u64>,
    back: bool,
    prefix: &str,
) -> Result<Vec<DiffEntry>, Error> {
    let mut folded = BTreeMap::new();
    for seq in commits {
        let entries = DIFFS.get(ctx, &seq)?.ok_or_else(|| {
            corrupt(
                "diff/",
                &seq.to_be_bytes(),
                "files recorded no changes for this commit",
            )
        })?;
        for entry in entries {
            fold(&mut folded, segments(&entry.path)?, entry.kind);
        }
    }
    let mut out = Vec::new();
    for (segments, (first, last)) in folded {
        let Some(kind) = net(first, last) else {
            continue;
        };
        let kind = match (back, kind) {
            (true, DiffKind::Added) => DiffKind::Removed,
            (true, DiffKind::Removed) => DiffKind::Added,
            (_, kind) => kind,
        };
        push(&mut out, &join(&segments), kind, prefix);
    }
    Ok(out)
}

fn fold(
    folded: &mut BTreeMap<Vec<String>, (DiffKind, DiffKind)>,
    segments: Vec<String>,
    kind: DiffKind,
) {
    if kind == DiffKind::Removed {
        let past = (Bound::Excluded(&segments), Bound::Unbounded);
        let beneath: Vec<Vec<String>> = (folded.range::<Vec<String>, _>(past))
            .map(|(path, _)| path)
            .take_while(|path| path.starts_with(&segments))
            .cloned()
            .collect();
        for path in beneath {
            folded.remove(&path);
        }
    }
    folded
        .entry(segments)
        .and_modify(|(_, last)| *last = kind)
        .or_insert((kind, kind));
}

fn net(first: DiffKind, last: DiffKind) -> Option<DiffKind> {
    match (first, last) {
        (DiffKind::Added, DiffKind::Removed) => None,
        (DiffKind::Added, _) => Some(DiffKind::Added),
        (_, DiffKind::Removed) => Some(DiffKind::Removed),
        _ => Some(DiffKind::Modified),
    }
}

fn diff_trees(
    ctx: &QueryCtx,
    from: &BlobId,
    to: &BlobId,
    base: &str,
    prefix: &str,
    ages: (At, At),
    out: &mut Vec<DiffEntry>,
) -> Result<(), Error> {
    if from == to {
        return Ok(());
    }
    let (from, to) = (
        Folder::read(ctx, from, ages.0)?,
        Folder::read(ctx, to, ages.1)?,
    );
    let mut names = BTreeSet::new();
    for entry in from.nodes().chain(to.nodes()) {
        names.insert(entry?.0);
    }
    for name in names {
        let path = format!("{base}/{name}");
        if !may_hold(&path, prefix) {
            continue;
        }
        match (from.node(name)?, to.node(name)?) {
            (Some(old), None) => side(ctx, &path, &old, DiffKind::Removed, prefix, ages.0, out)?,
            (None, Some(new)) => side(ctx, &path, &new, DiffKind::Added, prefix, ages.1, out)?,
            (Some(old), Some(new)) if old == new => {}
            (Some(Node::Dir { tree: old, .. }), Some(Node::Dir { tree: new, .. })) => {
                diff_trees(ctx, &old, &new, &path, prefix, ages, out)?
            }
            (Some(old), Some(new)) => {
                push(out, &path, DiffKind::Modified, prefix);
                children(ctx, &path, &old, DiffKind::Removed, prefix, ages.0, out)?;
                children(ctx, &path, &new, DiffKind::Added, prefix, ages.1, out)?;
            }
            (None, None) => unreachable!("every name came from one side"),
        }
    }
    Ok(())
}

fn side(
    ctx: &QueryCtx,
    path: &str,
    node: &Node,
    kind: DiffKind,
    prefix: &str,
    at: At,
    out: &mut Vec<DiffEntry>,
) -> Result<(), Error> {
    push(out, path, kind, prefix);
    children(ctx, path, node, kind, prefix, at, out)
}

fn children(
    ctx: &QueryCtx,
    base: &str,
    node: &Node,
    kind: DiffKind,
    prefix: &str,
    at: At,
    out: &mut Vec<DiffEntry>,
) -> Result<(), Error> {
    let Node::Dir { tree: dir, .. } = node else {
        return Ok(());
    };
    for entry in Folder::read(ctx, dir, at)?.nodes() {
        let (name, child) = entry?;
        let path = format!("{base}/{name}");
        if may_hold(&path, prefix) {
            side(ctx, &path, &child, kind, prefix, at, out)?;
        }
    }
    Ok(())
}

fn push(out: &mut Vec<DiffEntry>, path: &str, kind: DiffKind, prefix: &str) {
    if !path.starts_with(prefix) {
        return;
    }
    out.push(DiffEntry {
        path: path.to_owned(),
        kind,
    });
}
