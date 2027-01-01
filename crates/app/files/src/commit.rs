//! One commit: each change checked against the `changed/` and `touched/` rows written since its
//! base, the head's tree edited change by change with every object on its path's lines, then a new
//! snapshot that records its diff and what stands at each path it changed (`now.rs`). A change
//! rewrites its nearest guard; a move carries its guards.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{
    AccountNumber, BlobId, Error, ExecCtx, Need, Principal, QueryCtx, Reply, corrupt, invalid,
    stale,
};

use crate::extensions::Index;
use crate::letting_go::LetGo;
use crate::now::{Landed, Outcome, Tree};
use crate::objects::{
    COMMIT_CHUNKS, FileObj, Folders, SnapshotObj, digest, put_file, put_snapshot, stage_chunks,
};
use crate::paths::{Roots, change_path, join};
use crate::places::spelled;
use crate::state::{
    CHANGED, COUNT, DIFFS, FILE_LIMIT, HEAD, HISTORY, RECORDED_FROM, SNAPSHOTS, TOUCHED,
    changed_after, minted, newest_first, recorded_since,
};
use crate::tables::FolderNow;
use crate::tree::{Built, Met, TreeEdit};
use crate::workspace::Told;
use crate::{Change, Content, DiffEntry, DiffKind, Node, PUT_FOR, SnapshotRow};

/// Who reads what a commit writes.
pub(crate) enum ReadBy<'a> {
    Anyone,
    /// The account whose personal folder this is: its updates are indexed and never announced.
    PersonalFolder(&'a str),
    /// The account whose personal folder this commit makes or closes.
    PersonalFolderItself,
    Only(Vec<AccountNumber>),
}

enum Step {
    Put {
        segments: Vec<String>,
        exec: bool,
        meta: BTreeMap<String, String>,
        size: u64,
        chunks: Vec<BlobId>,
    },
    Mkdir(Vec<String>),
    Remove(Vec<String>),
    Rename {
        from: Vec<String>,
        to: Vec<String>,
    },
    Symlink {
        segments: Vec<String>,
        target: String,
    },
}

impl Step {
    fn paths(&self) -> Vec<&[String]> {
        match self {
            Step::Put { segments, .. }
            | Step::Mkdir(segments)
            | Step::Remove(segments)
            | Step::Symlink { segments, .. } => vec![segments],
            Step::Rename { from, to } => vec![from, to],
        }
    }

    fn leaves_to_open(&self) -> Option<&[String]> {
        match self {
            Step::Put { meta, .. } if meta.contains_key(PUT_FOR) => None,
            Step::Remove(_) => None,
            Step::Put { segments, .. }
            | Step::Mkdir(segments)
            | Step::Symlink { segments, .. }
            | Step::Rename { to: segments, .. } => Some(segments),
        }
    }
}

pub(crate) fn needs(changes: &[Change]) -> Vec<Need> {
    changes
        .iter()
        .flat_map(|change| match change {
            Change::Put { path, .. } | Change::Mkdir { path } | Change::Symlink { path, .. } => {
                vec![Need::write(path.clone())]
            }
            Change::Remove { path } => vec![Need::delete(path.clone())],
            Change::Move { from, to } => vec![Need::write(from.clone()), Need::write(to.clone())],
            Change::SetOwnership { .. } => Vec::new(),
        })
        .collect()
}

pub(crate) fn commit(
    ctx: &ExecCtx,
    author: Principal,
    base: Option<BlobId>,
    message: String,
    changes: Vec<Change>,
    read_by: ReadBy,
) -> Result<BlobId, Error> {
    if changes.is_empty() {
        return Err(invalid("a commit carries at least one change"));
    }
    crate::letting_go::keep_what_another_build_wrote(ctx)?;
    let base = base
        .as_ref()
        .map(|id| minted(ctx, id))
        .transpose()?
        .map(|row| row.seq);
    let head = HEAD.get(ctx)?;
    let steps = plan(ctx, changes)?;
    let alone = steps.len() == 1;
    let by = author.account();
    let roots = Roots::read(ctx)?;
    let limit = FILE_LIMIT.get(ctx)?;
    let folders = Folders::of(ctx);
    let edit = TreeEdit::over(&folders, head.as_ref().map(|row| row.root));
    for step in &steps {
        if let Step::Put {
            segments,
            size,
            chunks,
            ..
        } = step
        {
            crate::file_limit::admit(ctx, limit, &edit, segments, *size, chunks)?;
        }
    }
    let told: Vec<Told> = (steps.iter())
        .filter_map(|step| match step {
            Step::Remove(segments) => Some(Told::Ended(segments.clone())),
            Step::Rename { from, to } => Some(Told::Moved(from.clone(), to.clone())),
            Step::Put { .. } | Step::Mkdir(_) | Step::Symlink { .. } => None,
        })
        .collect();
    let mut named = BTreeSet::new();
    let mut left_to_open = BTreeSet::new();
    for step in &steps {
        if by.is_some() {
            for segments in step.paths() {
                roots.beneath(segments)?;
            }
        }
        unchanged_since_base(&folders, base, head.as_ref(), &step.paths())?;
        named.extend(step.paths().into_iter().map(<[String]>::to_vec));
        left_to_open.extend(step.leaves_to_open().map(<[String]>::to_vec));
    }
    let mut guards = crate::guards::Guards::over(ctx, &named);
    let mut applying = Applying {
        ctx,
        by,
        roots: &roots,
        names_are_open: names_are_open(ctx, &read_by, &steps)?,
        edit,
        let_go: LetGo::a_page(),
        landed: Vec::new(),
        entries: Vec::new(),
    };
    for step in steps {
        guard(&mut guards, ctx, by, alone, &roots, &step)?;
        applying.apply(step)?;
    }
    let Applying {
        edit,
        mut let_go,
        landed,
        entries,
        ..
    } = applying;
    crate::homes::record_those_made_before(ctx, &roots)?;
    for segments in &named {
        crate::homes::settle(ctx, &roots, segments, by)?;
    }
    let outcome = Outcome::of(&edit, &entries)?;
    let Built { root, folders } = edit.build(ctx)?;
    ctx.blob_release_lines(COMMIT_CHUNKS.to_vec());
    let snapshot = SnapshotObj {
        root,
        parent: head.map(|row| row.id),
        author,
        height: ctx.env().height,
        time: ctx.env().time,
        message,
    };
    let id = put_snapshot(ctx, &snapshot)?;
    let personal = match &read_by {
        ReadBy::PersonalFolder(folder) => Some(*folder),
        ReadBy::Anyone | ReadBy::Only(_) | ReadBy::PersonalFolderItself => None,
    };
    let row = record(ctx, id, snapshot, &named, entries, personal)?;
    outcome.keep(ctx, row.seq, folders, &landed);
    for Landed { from, to, .. } in landed {
        let_go.follow(ctx, row.seq, from, to);
    }
    crate::commits::name(ctx, row.seq, &read_by);
    let_go.end(ctx)?;
    crate::watchers::tell(ctx, &row)?;
    crate::watchers::announce(ctx, &row, &named, &left_to_open, read_by)?;
    crate::workspace::tell(ctx, &told);
    ctx.set_return_data(abi::encode(&id));
    Ok(id)
}

fn plan(ctx: &ExecCtx, changes: Vec<Change>) -> Result<Vec<Step>, Error> {
    let mut seen = BTreeSet::new();
    let mut touch = |segments: &Vec<String>| {
        let fresh = seen.insert(segments.clone());
        if !fresh {
            return Err(invalid(format!(
                "{} is touched twice in one commit: combine its changes into a single entry",
                join(segments)
            )));
        }
        Ok(())
    };
    let mut steps = Vec::with_capacity(changes.len());
    for change in changes {
        let step = match change {
            Change::Put {
                path,
                exec,
                meta,
                content,
            } => {
                let segments = change_path(&path)?;
                touch(&segments)?;
                check_meta(&meta)?;
                let Content::Chunks { size, chunks } = content;
                stage_chunks(ctx, size, &chunks)?;
                Step::Put {
                    segments,
                    exec,
                    meta,
                    size,
                    chunks,
                }
            }
            Change::Mkdir { path } => {
                let segments = change_path(&path)?;
                touch(&segments)?;
                Step::Mkdir(segments)
            }
            Change::Remove { path } => {
                let segments = change_path(&path)?;
                touch(&segments)?;
                Step::Remove(segments)
            }
            Change::Move { from, to } => {
                let from = change_path(&from)?;
                let to = change_path(&to)?;
                touch(&from)?;
                touch(&to)?;
                Step::Rename { from, to }
            }
            Change::Symlink { path, target } => {
                let segments = change_path(&path)?;
                touch(&segments)?;
                if target.is_empty() {
                    return Err(invalid("a symlink's target is not empty"));
                }
                Step::Symlink { segments, target }
            }
            Change::SetOwnership { .. } => return Err(retired()),
        };
        steps.push(step);
    }
    Ok(steps)
}

pub(crate) fn retired() -> Error {
    ::program::unauthorized(
        "who writes a path is its guard's policy to say: its owner guards it (Guard)",
    )
}

fn check_meta(meta: &BTreeMap<String, String>) -> Result<(), Error> {
    if meta.keys().any(String::is_empty) {
        return Err(invalid("a metadata key is not empty"));
    }
    Ok(())
}

fn there_already(segments: &[String]) -> Error {
    stale(format!(
        "{} is there already, and a commit with no base writes over nothing: give the snapshot you read it at as base, the id LastChange answers for it",
        join(segments)
    ))
}

fn moved_since(
    ctx: &QueryCtx,
    segments: &[String],
    moved: &[String],
    seq: u64,
) -> Result<Error, Error> {
    let row = HISTORY.get(ctx, &newest_first(seq))?.ok_or_else(|| {
        corrupt(
            "history/",
            &newest_first(seq).to_be_bytes(),
            "files recorded a change by a commit it keeps no row of",
        )
    })?;
    let what = match moved.len() == segments.len() {
        true => "it".to_owned(),
        false => format!("{} above it", join(moved)),
    };
    let by = match &row.author {
        Principal::Account(number) => format!("account {number}"),
        Principal::Root => "the network".to_owned(),
    };
    Ok(stale(format!(
        "{} changed since the base snapshot: snapshot {} (seq {}, by {by} at block {}, {:?}) changed {what}; read it at the head and retry",
        join(segments),
        abi::hex(row.id.digest()),
        row.seq,
        row.height,
        row.message
    )))
}

fn unchanged_since_base(
    folders: &Folders,
    base: Option<u64>,
    head: Option<&SnapshotRow>,
    touched: &[&[String]],
) -> Result<(), Error> {
    let ctx = folders.ctx();
    let Some(head) = head else {
        return Ok(());
    };
    let Some(base) = base else {
        let now = Tree::now(ctx)?;
        for segments in touched {
            if now.node(folders, segments)?.is_some() {
                return Err(there_already(segments));
            }
        }
        return Ok(());
    };
    if base == head.seq {
        return Ok(());
    }
    if !recorded_since(ctx, base)? {
        return Err(stale(
            "the base snapshot is older than the changes files records: read again and retry",
        ));
    }
    for segments in touched {
        if let Some((seq, len)) = changed_after(ctx, segments, base)? {
            return Err(moved_since(ctx, segments, &segments[..len], seq)?);
        }
    }
    Ok(())
}

fn entry(segments: &[String], kind: DiffKind) -> DiffEntry {
    DiffEntry {
        path: join(segments),
        kind,
    }
}

fn guard(
    guards: &mut crate::guards::Guards,
    ctx: &ExecCtx,
    by: Option<AccountNumber>,
    alone: bool,
    roots: &Roots,
    step: &Step,
) -> Result<(), Error> {
    match step {
        Step::Put { segments, meta, .. } => {
            guards.replace(ctx, segments)?;
            if let Some(by) = by {
                let taken_out_by = crate::guards::taken_out_by(meta);
                guards.claim_carried(ctx, roots, by, segments, taken_out_by)?;
            }
        }
        Step::Symlink { segments, .. } => {
            guards.replace(ctx, segments)?;
            if let Some(by) = by {
                guards.claim_carried(ctx, roots, by, segments, None)?;
            }
        }
        Step::Mkdir(segments) => {
            guards.touch(ctx, segments)?;
            if let Some(by) = by {
                guards.claim_carried(ctx, roots, by, segments, None)?;
            }
        }
        Step::Remove(segments) => guards.remove(ctx, segments)?,
        Step::Rename { from, to } => guards.rename(ctx, from, to, alone)?,
    }
    Ok(())
}

fn names_are_open(ctx: &QueryCtx, read_by: &ReadBy, steps: &[Step]) -> Result<bool, Error> {
    let first = steps.first().map(Step::paths).unwrap_or_default();
    match (read_by, first.first()) {
        (ReadBy::Anyone, _) | (_, None) => Ok(true),
        (
            ReadBy::PersonalFolder(_) | ReadBy::PersonalFolderItself | ReadBy::Only(_),
            Some(path),
        ) => Ok(!crate::sealed::is_beneath_one(ctx, path)?),
    }
}

/// A commit's changes applied one by one: the tree they make, what they leave, and the diff so far.
struct Applying<'a> {
    ctx: &'a ExecCtx,
    by: Option<AccountNumber>,
    roots: &'a Roots,
    names_are_open: bool,
    edit: TreeEdit<'a>,
    let_go: LetGo,
    landed: Vec<Landed>,
    entries: Vec<DiffEntry>,
}

impl<'a> Applying<'a> {
    fn apply(&mut self, step: Step) -> Result<(), Error> {
        let Applying { ctx, by, roots, .. } = *self;
        match step {
            Step::Put {
                segments,
                exec,
                meta,
                size,
                chunks,
            } => {
                let kind = self.written(&segments)?;
                let over_a_file = self.edit.has_a_file_at(&segments)?;
                let created = self.index().created(&segments, over_a_file)?;
                let lines = self.replaced(&segments)?;
                let object = FileObj { size, chunks, meta };
                let file = put_file(ctx, abi::encode(&object), &lines)?;
                let node = Node::File { file, size, exec };
                self.found(&segments, Met::File(node.clone()), created)?;
                self.edit.put(ctx, &segments, node, by, roots)?;
                self.made()?;
                self.entries.push(entry(&segments, kind));
            }
            Step::Mkdir(segments) => {
                self.edit.mkdir(ctx, &segments, by, roots)?;
                self.made()?;
                self.newly_made(&segments)?;
            }
            Step::Remove(segments) => {
                let left = self.edit.remove(ctx, &segments)?;
                self.let_go.leave(ctx, &self.edit, &segments, left, false)?;
                self.entries.push(entry(&segments, DiffKind::Removed));
            }
            Step::Rename { from, to } => {
                let node = self.edit.rename(ctx, &from, &to, by, roots)?;
                self.made()?;
                if self.names_are_open {
                    self.index().moved(&from, &to)?;
                }
                if let Node::Dir { tree, entries } = node {
                    self.landed.push(Landed {
                        from: join(&from),
                        to: join(&to),
                        tree: FolderNow { tree, entries },
                    });
                }
                self.entries.push(entry(&from, DiffKind::Removed));
                self.entries.push(entry(&to, DiffKind::Added));
                if let Some(checker) = ::program::access_checker(&ctx.env().roles).cloned() {
                    let carried = access_role::Op::Move {
                        program: ctx.env().program.clone(),
                        from: join(&from),
                        to: join(&to),
                    };
                    ctx.emit(checker, &carried, Reply::None);
                }
            }
            Step::Symlink { segments, target } => {
                let kind = self.written(&segments)?;
                let is_modified = matches!(kind, DiffKind::Modified);
                let created = self.index().created(&segments, is_modified)?;
                self.replaced(&segments)?;
                self.found(&segments, Met::Another, created)?;
                let link = Node::Symlink { target };
                self.edit.put(ctx, &segments, link, by, roots)?;
                self.made()?;
                self.entries.push(entry(&segments, kind));
            }
        }
        Ok(())
    }

    fn index(&self) -> Index<'_, 'a> {
        Index::beside(self.ctx, &self.edit)
    }

    fn found(&self, segments: &[String], met: Met, created: u64) -> Result<(), Error> {
        if self.names_are_open {
            self.index().put(segments, met, created)?;
        }
        Ok(())
    }

    fn replaced(&mut self, segments: &[String]) -> Result<Vec<u8>, Error> {
        let Applying { ctx, by, roots, .. } = *self;
        let left = match self.edit.holds(segments)? {
            true => self.edit.take(ctx, segments)?,
            false => None,
        };
        let before = left.as_ref().map(|left| spelled(&left.lines));
        if let Some(left) = left {
            (self.let_go).leave(ctx, &self.edit, segments, left, true)?;
        }
        let lines = self.edit.place(ctx, segments, by, roots)?;
        if let Some(before) = before.filter(|before| *before != spelled(&lines)) {
            self.index().replaced(&before, segments)?;
        }
        Ok(lines)
    }

    fn written(&self, segments: &[String]) -> Result<DiffKind, Error> {
        Ok(match self.edit.holds(segments)? {
            true => DiffKind::Modified,
            false => DiffKind::Added,
        })
    }

    fn made(&mut self) -> Result<(), Error> {
        for dir in self.edit.made() {
            self.newly_made(&dir)?;
        }
        Ok(())
    }

    fn newly_made(&mut self, dir: &[String]) -> Result<(), Error> {
        let created = self.index().created(dir, false)?;
        self.found(dir, Met::Another, created)?;
        self.entries.push(entry(dir, DiffKind::Added));
        Ok(())
    }
}

fn record(
    ctx: &ExecCtx,
    id: BlobId,
    snapshot: SnapshotObj,
    named: &BTreeSet<Vec<String>>,
    entries: Vec<DiffEntry>,
    personal: Option<&str>,
) -> Result<SnapshotRow, Error> {
    let seq = COUNT.get(ctx)?.unwrap_or(0) + 1;
    let row = SnapshotRow {
        id,
        seq,
        parent: snapshot.parent,
        root: snapshot.root,
        author: snapshot.author,
        height: snapshot.height,
        time: snapshot.time,
        message: snapshot.message,
    };
    COUNT.put(ctx, &seq);
    HISTORY.put(ctx, &newest_first(seq), &row);
    SNAPSHOTS.put(ctx, &digest(&id)?, &seq);
    HEAD.put(ctx, &row);
    let mut changed = BTreeSet::new();
    for segments in named {
        if let Some(folder) = personal {
            crate::sealed::updates::record(ctx, folder, segments, seq)?;
        }
        TOUCHED.put(ctx, &join(segments), &seq);
        changed.extend((1..=segments.len()).map(|len| join(&segments[..len])));
    }
    for path in changed {
        CHANGED.put(ctx, &path, &seq);
    }
    DIFFS.put(ctx, &seq, &entries);
    if RECORDED_FROM.get(ctx)?.is_none() {
        RECORDED_FROM.put(ctx, &seq);
    }
    Ok(row)
}
