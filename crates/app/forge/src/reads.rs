//! Object reads over the existing loose-object store; no pack parsing and
//! no persistent writes.
use crate::apart::{self, Apart};
use crate::objects::{ObjectStore, object_not_held};
use crate::ops::{cap, refusal_of};
use crate::spine::{Reads, Shortened};
use crate::state::{
    ACTIVITY, REFS, REPOS, STATUSES, load_bounds, load_repo, parse_oid, ref_key, repo_hash,
    resolve, storage,
};
use crate::*;
use ::program::Error;
use ::program::{QueryCtx, code, invalid, not_found};
use forge_trait::Lineage;
use gitcore::{Commit, Hash, Kind, Link, Mode, Objects, Oid, Signature, Tree};
use store::Listing;

pub struct Reading<'a> {
    pub store: ObjectStore<'a>,
    pub hash: Hash,
    pub bounds: &'a Bounds,
}
impl Reading<'_> {
    // The same question for reads that no later page can take up (`ObjectStore::without_a_page`).
    pub(crate) fn without_a_page(&self) -> Reading<'_> {
        Reading {
            store: self.store.without_a_page(),
            hash: self.hash,
            bounds: self.bounds,
        }
    }
    // The same question for a walk of what changed between two trees (`ObjectStore::listing_changes`).
    pub(crate) fn listing_changes(&self) -> Reading<'_> {
        Reading {
            store: self.store.listing_changes(),
            hash: self.hash,
            bounds: self.bounds,
        }
    }
    pub fn result<T>(&self, r: gitcore::Result<T>) -> Result<T, Error> {
        r.map_err(refusal_of)
    }
    pub fn oid(&self, s: &str) -> Result<Oid, Error> {
        parse_oid(self.hash, s)
    }
    fn link(&self, id: &Oid) -> Result<Link, Error> {
        self.result(self.store.link(id))?
            .ok_or_else(|| object_not_held(id))
    }
    pub fn commit_id(&self, mut id: Oid) -> Result<Oid, Error> {
        loop {
            match self.link(&id)? {
                Link::Tag(object) => id = object,
                Link::Commit(_) => return Ok(id),
                _ => return Err(invalid("expected a commit or a tag pointing to a commit")),
            }
        }
    }
    pub fn commit(&self, id: &Oid) -> Result<Commit, Error> {
        let object = self
            .result(self.store.get(id))?
            .ok_or_else(|| object_not_held(id))?;
        if object.kind != Kind::Commit {
            return Err(invalid("expected a commit object"));
        }
        self.result(Commit::parse(&object.body, self.hash))
    }
    fn apart(&self, into: Oid, from: &[Oid]) -> Result<Vec<Option<Apart>>, Error> {
        let walk = cap(self.bounds.log_walk);
        let read = Shortened::of_the_first(self.store.clone(), from, into, walk);
        let (history, from) = self.result(read)?;
        let left_out = |id: &Oid| history.left_out(id);
        self.result(apart::apart(&history, left_out, into, from, walk))
    }
    pub fn tree(&self, id: &Oid) -> Result<Tree, Error> {
        let object = self
            .result(self.store.get(id))?
            .ok_or_else(|| object_not_held(id))?;
        if object.kind != Kind::Tree {
            return Err(invalid("expected a tree object"));
        }
        self.result(Tree::parse(&object.body, self.hash))
    }
    pub fn tree_id(&self, at: &str) -> Result<Oid, Error> {
        let mut id = self.oid(at)?;
        loop {
            match self.link(&id)? {
                Link::Tag(object) => id = object,
                Link::Tree => return Ok(id),
                Link::Commit(commit) => return Ok(commit.tree),
                Link::Blob => {
                    return Err(invalid(
                        "this id is a file's: folders are read at a commit, a tree or a tag of one, and Blob reads a file by its id",
                    ));
                }
            }
        }
    }
    // The directory at `path` under the commit, the tree or the tag of one `at`.
    pub fn folder(&self, at: &str, path: &[u8]) -> Result<Oid, Error> {
        crate::changes::check_path(path, true)?;
        let root = self.tree_id(at)?;
        if path.is_empty() {
            return Ok(root);
        }
        let entry = self
            .result(gitcore::walk::tree_at_path(&self.store, &root, path))?
            .ok_or_else(|| not_found("nothing stands at this path in that commit: forge_find lists the paths that start with a prefix"))?;
        if entry.mode != Mode::Directory {
            return Err(invalid("tree path names a directory"));
        }
        Ok(entry.id)
    }
    pub fn blob(&self, id: &Oid, range: Option<ByteRange>) -> Result<BlobView, Error> {
        let header = self.result(self.store.header(id))?;
        if header.kind != "blob" {
            return Err(invalid("expected a blob object"));
        }
        let requested = range.unwrap_or(ByteRange {
            offset: 0,
            len: header.len.min(self.bounds.blob_bytes),
        });
        if requested.offset > header.len
            || requested.len > self.bounds.blob_bytes
            || requested.offset.checked_add(requested.len).is_none()
        {
            return Err(invalid("invalid blob byte range"));
        }
        let mut blob = BlobView {
            oid: id.to_hex(),
            size: header.len,
            content: Content::Oversize,
            range: ByteRange {
                offset: requested.offset,
                len: 0,
            },
            bytes: Vec::new(),
        };
        if header.len > self.bounds.blob_bytes {
            if range.is_some() {
                let len = requested.len.min(header.len - requested.offset);
                self.judged_range(id, &mut blob, len)?;
            }
            return Ok(blob);
        }
        let object = self
            .result(self.store.get(id))?
            .ok_or_else(|| object_not_held(id))?;
        if object.body.contains(&0) || std::str::from_utf8(&object.body).is_err() {
            blob.content = Content::Binary;
            return Ok(blob);
        }
        blob.content = Content::Text;
        let end = requested
            .offset
            .saturating_add(requested.len)
            .min(header.len);
        blob.bytes = object.body[requested.offset as usize..end as usize].to_vec();
        blob.range.len = blob.bytes.len() as u64;
        Ok(blob)
    }

    fn judged_range(&self, id: &Oid, blob: &mut BlobView, len: u64) -> Result<(), Error> {
        let bytes = self
            .store
            .read(id, blob.range.offset, len)
            .map_err(crate::ops::refusal_of)?
            .ok_or_else(|| object_not_held(id))?;
        blob.range.len = bytes.len() as u64;
        if bytes.contains(&0) || !utf8_within(&bytes) {
            blob.content = Content::Binary;
            return Ok(());
        }
        blob.content = Content::Text;
        blob.bytes = bytes;
        Ok(())
    }
}

fn utf8_within(bytes: &[u8]) -> bool {
    let cut = bytes
        .iter()
        .take(3)
        .take_while(|byte| **byte & 0xC0 == 0x80)
        .count();
    match std::str::from_utf8(&bytes[cut..]) {
        Ok(_) => true,
        Err(error) => error.error_len().is_none(),
    }
}

fn signature(sig: Signature) -> GitSignature {
    GitSignature {
        name: sig.name,
        email: sig.email,
        time: sig.time,
        offset_minutes: sig.offset_minutes,
    }
}
pub fn entry_kind(mode: Mode) -> EntryKind {
    match mode {
        Mode::Regular => EntryKind::File,
        Mode::Executable => EntryKind::Executable,
        Mode::Symlink => EntryKind::Symlink,
        Mode::Directory => EntryKind::Directory,
        Mode::Gitlink => EntryKind::Gitlink,
    }
}
pub(crate) fn reading<'a>(
    ctx: &'a QueryCtx,
    name: &str,
    bounds: &'a Bounds,
    reads: u64,
) -> Result<Reading<'a>, Error> {
    let hash = repo_hash(&load_repo(ctx, name)?);
    Ok(by_hash(ctx, hash, bounds, reads))
}

pub(crate) fn by_hash<'a>(
    ctx: &'a QueryCtx,
    hash: Hash,
    bounds: &'a Bounds,
    reads: u64,
) -> Reading<'a> {
    Reading {
        store: ObjectStore::querying(ctx, bounds, reads),
        hash,
        bounds,
    }
}

/// A page of the history below `from`, less what `exclude` reaches.
pub fn log(
    ctx: &QueryCtx,
    height: u64,
    bounds: &Bounds,
    name: &str,
    from: &Revision,
    exclude: Option<&Revision>,
    listing: impl FnOnce(&[Oid]) -> Result<Listing, Error>,
) -> Result<Reply, Error> {
    let reads = bounds.log_walk.saturating_mul(3).saturating_add(2);
    let r = reading(ctx, name, bounds, reads)?;
    let tip = r.commit_id(resolve(ctx, name, from, r.hash)?)?;
    let hidden = match exclude {
        Some(exclude) => vec![r.commit_id(resolve(ctx, name, exclude, r.hash)?)?],
        None => Vec::new(),
    };
    let listing = listing(&[&[tip][..], &hidden].concat())?;
    let ids = match hidden.is_empty() {
        true => {
            let most = listing
                .offset()?
                .saturating_add(listing.limit() as usize)
                .saturating_add(1);
            r.result(gitcore::walk::newest(
                &r.store,
                &[tip],
                most,
                cap(bounds.log_walk),
            ))?
        }
        false => {
            let (store, walk) = (r.store.clone(), cap(bounds.log_walk));
            let history = Shortened::between(store, Reads::AsGit, &[tip], &hidden, walk);
            let history = r.result(history)?;
            r.result(gitcore::walk::commits(&history, &[tip], &hidden, walk))?
        }
    };
    let page = listing.slice(&ids)?.try_map(|id| {
        let c = r.commit(&id)?;
        Ok(CommitInfo {
            oid: id.to_hex(),
            tree: c.tree.to_hex(),
            parents: c.parents.iter().map(Oid::to_hex).collect(),
            author: signature(c.author),
            committer: signature(c.committer),
            message: c.message,
        })
    })?;
    Ok(Reply::Log {
        height,
        tip: tip.to_hex(),
        page,
    })
}

/// A page of the directory at `path` under the commit, the tree or the tag of one `at`.
pub fn tree(
    ctx: &QueryCtx,
    height: u64,
    bounds: &Bounds,
    name: &str,
    at: &str,
    path: &[u8],
    listing: &Listing,
) -> Result<Reply, Error> {
    let r = reading(ctx, name, bounds, bounds.tree_walk)?;
    let tree = r.folder(at, path)?;
    let entries = r.tree(&tree)?.entries;
    Ok(Reply::Tree {
        height,
        tree: tree.to_hex(),
        page: listing.slice(&entries)?.map(|e| TreeInfo {
            name: e.name,
            oid: e.id.to_hex(),
            kind: entry_kind(e.mode),
        }),
    })
}

pub fn lines(
    ctx: &QueryCtx,
    height: u64,
    bounds: &Bounds,
    mut reads: Vec<LineRead>,
    listing: &Listing,
) -> Result<Reply, Error> {
    reads.sort();
    reads.dedup();
    let start = listing.offset()?;
    if start > reads.len() {
        return Err(invalid("cursor past the end of this listing"));
    }
    let store = ObjectStore::querying(ctx, bounds, bounds.tree_walk);
    let mut items = Vec::new();
    let mut line_bytes = 0u64;
    for read in reads.iter().skip(start).take(listing.limit() as usize) {
        let answered = file_lines(ctx, &store, bounds, read);
        let bytes: u64 = answered.as_ref().map_or(0, |file| {
            file.lines.iter().map(|line| line.len() as u64).sum()
        });
        let too_much = store.is_spent() || line_bytes.saturating_add(bytes) > bounds.blob_bytes;
        let page_full = !items.is_empty() && too_much;
        if page_full {
            break;
        }
        line_bytes = line_bytes.saturating_add(bytes);
        items.push((read.clone(), answered));
    }
    let end = start + items.len();
    let next = (end < reads.len()).then(|| (end as u64).to_be_bytes().to_vec());
    Ok(Reply::Lines {
        height,
        page: listing.page(items, next),
    })
}

pub(crate) fn file_lines(
    ctx: &QueryCtx,
    store: &ObjectStore,
    bounds: &Bounds,
    read: &LineRead,
) -> Option<FileLines> {
    let counted_from_one = read.first >= 1 && read.first <= read.last;
    if !counted_from_one {
        return None;
    }
    crate::changes::check_path(&read.path, false).ok()?;
    let r = Reading {
        store: store.clone(),
        hash: repo_hash(&load_repo(ctx, &read.repo).ok()?),
        bounds,
    };
    let root = r.tree_id(&read.at).ok()?;
    let entry = r
        .result(gitcore::walk::tree_at_path(&r.store, &root, &read.path))
        .ok()??;
    let is_file = matches!(entry.mode, Mode::Regular | Mode::Executable);
    if !is_file {
        return None;
    }
    let blob = r.blob(&entry.id, None).ok()?;
    let text = String::from_utf8_lossy(&blob.bytes);
    let every: Vec<&str> = text.lines().collect();
    let skipped = usize::try_from(read.first - 1).unwrap_or(usize::MAX);
    let taken = usize::try_from(read.last - read.first + 1).unwrap_or(usize::MAX);
    Some(FileLines {
        blob: blob.oid,
        content: blob.content,
        total: every.len() as u64,
        first: read.first,
        lines: every
            .iter()
            .skip(skipped)
            .take(taken)
            .map(|line| (*line).to_owned())
            .collect(),
    })
}

/// One blob, or the asked range of it.
pub fn blob(
    ctx: &QueryCtx,
    height: u64,
    bounds: &Bounds,
    name: &str,
    oid: &str,
    range: Option<ByteRange>,
) -> Result<Reply, Error> {
    let r = reading(ctx, name, bounds, bounds.tree_walk)?;
    Ok(Reply::Blob {
        height,
        blob: r.blob(&r.oid(oid)?, range)?,
    })
}

/// A page of the files that differ from `base` (the empty tree if none)
/// to `head`, under `path` if given.
#[allow(clippy::too_many_arguments)]
pub fn diff(
    ctx: &QueryCtx,
    height: u64,
    bounds: &Bounds,
    name: &str,
    base: &Option<String>,
    head: &str,
    path: Option<&[u8]>,
    listing: &Listing,
) -> Result<Reply, Error> {
    let r = reading(ctx, name, bounds, bounds.tree_walk)?;
    crate::diffs::query(&r, height, base, head, path, listing)
}

pub fn diff_stat(
    ctx: &QueryCtx,
    height: u64,
    bounds: &Bounds,
    name: &str,
    base: &Option<String>,
    head: &str,
    listing: &Listing,
) -> Result<Reply, Error> {
    let r = reading(ctx, name, bounds, bounds.tree_walk)?;
    crate::diffs::stat(&r, height, base, head, listing)
}

// The reads of a question that walks two histories: each side's commits within the walk bound, and
// the trees where they meet.
pub(crate) fn compare_reads(bounds: &Bounds) -> u64 {
    bounds
        .log_walk
        .saturating_mul(2)
        .saturating_add(bounds.tree_walk)
}

/// How `from` stands against `into`: ahead, behind, and their base.
pub fn comparison(
    ctx: &QueryCtx,
    height: u64,
    bounds: &Bounds,
    name: &str,
    from: &Revision,
    into: &Revision,
) -> Result<Reply, Error> {
    let r = reading(ctx, name, bounds, compare_reads(bounds))?;
    let into = r.commit_id(resolve(ctx, name, into, r.hash)?)?;
    let comparison = counted(ctx, &r, name, from, into)?;
    Ok(Reply::Compare { height, comparison })
}

// Each of `from` against `into`, all in one walk, which reads twice what one branch's does: the
// branches it leaves to the next question may have been half of it. One past the walk bound, or that
// is no commit, is refused alone.
pub fn comparisons(
    ctx: &QueryCtx,
    height: u64,
    bounds: &Bounds,
    name: &str,
    from: &[Revision],
    into: &Revision,
) -> Result<Reply, Error> {
    let r = reading(ctx, name, bounds, compare_reads(bounds).saturating_mul(2))?;
    let into = r.commit_id(resolve(ctx, name, into, r.hash)?)?;
    let from = &from[..from.len().min(apart::TOGETHER)];
    let tip = |from| r.commit_id(resolve(ctx, name, from, r.hash)?);
    let tips: Vec<Result<Oid, Error>> = from.iter().map(tip).collect();
    let held: Vec<Oid> = tips
        .iter()
        .filter_map(|tip| tip.as_ref().ok().copied())
        .collect();
    let mut apart = r.apart(into, &held)?.into_iter();
    let mut compared: Vec<Compared> = Vec::with_capacity(from.len());
    for (revision, tip) in from.iter().zip(tips) {
        let comparison = match tip {
            Ok(tip) => {
                let Some(apart) = apart.next() else {
                    break;
                };
                stands(tip, into, apart)
            }
            Err(refusal) => Err(refusal),
        };
        let tally = match comparison {
            Ok(comparison) => Tally::Counted(comparison),
            Err(refusal) => Tally::Refused(refusal.message),
        };
        compared.push(Compared {
            from: revision.clone(),
            tally,
        });
    }
    Ok(Reply::Compares {
        height,
        into: into.to_hex(),
        compared,
    })
}

pub(crate) fn counted(
    ctx: &QueryCtx,
    r: &Reading<'_>,
    name: &str,
    from: &Revision,
    into: Oid,
) -> Result<Comparison, Error> {
    let from = r.commit_id(resolve(ctx, name, from, r.hash)?)?;
    let apart = r.apart(into, &[from])?.into_iter().next().flatten();
    stands(from, into, apart)
}

/// How `next` stands to `live` in the first of `repos` that holds `live`.
pub(crate) fn lineage(
    ctx: &QueryCtx,
    bounds: &Bounds,
    repos: &[String],
    live: &str,
    next: &str,
) -> Result<Lineage, Error> {
    let of = |r: &Reading<'_>, hex: &str| r.commit_id(parse_oid(r.hash, hex)?);
    for name in repos {
        let held =
            reading(ctx, name, bounds, compare_reads(bounds)).and_then(|r| Ok((of(&r, live)?, r)));
        let Some((live, r)) = unless_missing(held)? else {
            continue;
        };
        let Some(next) = unless_missing(of(&r, next))? else {
            return Ok(Lineage::Unheld);
        };
        let apart = r.apart(next, &[live])?.into_iter().next().flatten();
        return Ok(match stands(live, next, apart)?.mergeability {
            Mergeability::UpToDate => Lineage::Descends,
            Mergeability::FastForward => Lineage::Precedes,
            Mergeability::Diverged | Mergeability::Unrelated => Lineage::Apart,
        });
    }
    Ok(Lineage::Unknown)
}

// a repository, or a commit in one, that is not there, or an id that names none in it
fn unless_missing<T>(read: Result<T, Error>) -> Result<Option<T>, Error> {
    match read {
        Ok(found) => Ok(Some(found)),
        Err(refused) if [code::NOT_FOUND, code::INVALID_INPUT].contains(&refused.code.as_str()) => {
            Ok(None)
        }
        Err(refused) => Err(refused),
    }
}

fn stands(from: Oid, into: Oid, apart: Option<Apart>) -> Result<Comparison, Error> {
    let apart = apart.ok_or_else(|| refusal_of(gitcore::Error::CapReached))?;
    let mergeability = match apart.base {
        None => Mergeability::Unrelated,
        Some(b) if b == from => Mergeability::UpToDate,
        Some(b) if b == into => Mergeability::FastForward,
        Some(_) => Mergeability::Diverged,
    };
    Ok(Comparison {
        from: from.to_hex(),
        into: into.to_hex(),
        base: apart.base.map(|o| o.to_hex()),
        ahead: apart.ahead,
        behind: apart.behind,
        mergeability,
    })
}

pub fn repo_cards(
    ctx: &QueryCtx,
    bounds: &Bounds,
    listing: &Listing,
) -> Result<PageResponse<RepoCard>, Error> {
    ACTIVITY
        .page_of(ctx, &(), listing)?
        .try_map(|(_, name)| repo_card(ctx, bounds, name))
}

pub fn owned_repos(
    ctx: &QueryCtx,
    bounds: &Bounds,
    owner: &ownership_role::Party,
    listing: &Listing,
) -> Result<PageResponse<RepoCard>, Error> {
    crate::listing::owned(ctx, owner, listing)?.try_map(|name| repo_card(ctx, bounds, name))
}

pub(crate) fn repo_card(ctx: &QueryCtx, bounds: &Bounds, name: String) -> Result<RepoCard, Error> {
    let repo = load_repo(ctx, &name)?;
    let counts = crate::listing::counts(ctx, &name)?;
    let head = REFS
        .get(ctx, &ref_key(&name, &repo.settings.head))?
        .and_then(|target| head_commit(ctx, bounds, &name, &target).ok());
    Ok(RepoCard {
        branches: counts.branches,
        tags: counts.tags,
        open_changes: counts.open_changes,
        head,
        name,
        repo,
    })
}

fn head_commit(
    ctx: &QueryCtx,
    bounds: &Bounds,
    name: &str,
    target: &[u8],
) -> Result<HeadCommit, Error> {
    let r = reading(ctx, name, bounds, bounds.tree_walk)?;
    let target = Oid::from_bytes(r.hash, target).map_err(|e| storage(e.to_string()))?;
    let id = r.commit_id(target)?;
    let commit = r.commit(&id)?;
    let oid = id.to_hex();
    let summary = String::from_utf8_lossy(&commit.message)
        .lines()
        .next()
        .unwrap_or_default()
        .trim()
        .to_owned();
    Ok(HeadCommit {
        about: about(&r, &commit.tree).ok().flatten(),
        summary: one_line(&summary),
        author: signature(commit.author),
        checks: required_checks(ctx, name, &oid)?,
        oid,
    })
}

fn required_checks(ctx: &QueryCtx, name: &str, oid: &str) -> Result<Checks, Error> {
    let mut checks = Checks::default();
    for (context, reporter) in crate::checks::required(ctx, name)? {
        let row = (name.to_owned(), oid.to_owned(), reporter, context);
        match STATUSES.get(ctx, &row)?.map(|status| status.state) {
            Some(CheckState::Passed) => checks.passed += 1,
            Some(CheckState::Failed | CheckState::Errored) => checks.failed += 1,
            Some(CheckState::Pending | CheckState::Superseded { .. }) | None => checks.pending += 1,
        }
    }
    Ok(checks)
}

/// The commit of that full id, or none where the repository holds no such commit.
pub(crate) fn commit_held(ctx: &QueryCtx, name: &str, oid: &str) -> Result<Option<Commit>, Error> {
    let Some(repo) = REPOS.get(ctx, &name.to_owned())? else {
        return Ok(None);
    };
    let Ok(id) = parse_oid(repo_hash(&repo), oid) else {
        return Ok(None);
    };
    let bounds = load_bounds(ctx)?;
    match reading(ctx, name, &bounds, 1)?.commit(&id) {
        Ok(commit) => Ok(Some(commit)),
        Err(refused) if refused.code == code::NOT_FOUND => Ok(None),
        Err(refused) => Err(refused),
    }
}

const ONE_LINE: usize = 350;

pub(crate) fn one_line(text: &str) -> String {
    text.chars().take(ONE_LINE).collect()
}

fn about(r: &Reading, tree: &Oid) -> Result<Option<String>, Error> {
    let readme = r.tree(tree)?.entries.into_iter().find(|entry| {
        entry.mode == Mode::Regular && entry.name.to_ascii_lowercase().starts_with(b"readme")
    });
    let Some(readme) = readme else {
        return Ok(None);
    };
    if r.result(r.store.header(&readme.id))?.len > r.bounds.blob_bytes {
        return Ok(None);
    }
    let Some(object) = r.result(r.store.get(&readme.id))? else {
        return Ok(None);
    };
    Ok(first_paragraph(&String::from_utf8_lossy(&object.body)).map(|about| one_line(&about)))
}

fn first_paragraph(text: &str) -> Option<String> {
    let blocks = [
        "#", "![", "[![", "<", "|", "```", "- ", "* ", "> ", "---", "===",
    ];
    let mut words = Vec::new();
    for line in text.lines().map(str::trim) {
        let prose = !line.is_empty() && !blocks.iter().any(|block| line.starts_with(block));
        match (prose, words.is_empty()) {
            (true, _) => words.push(line),
            (false, true) => continue,
            (false, false) => break,
        }
    }
    (!words.is_empty()).then(|| words.join(" "))
}

#[cfg(test)]
mod tests {
    use super::first_paragraph;

    #[test]
    fn the_first_paragraph_skips_headings_badges_and_blocks_and_joins_its_lines() {
        let readme = "# forge\n\n[![ci](x)](y)\n\nGit repositories on the network:\n**refs**, commits and changes.\n\nMore below.\n";
        assert_eq!(
            first_paragraph(readme).as_deref(),
            Some("Git repositories on the network: **refs**, commits and changes.")
        );
        assert_eq!(first_paragraph("# Project\n"), None);
        assert_eq!(
            first_paragraph("- a list\n\nThen prose.").as_deref(),
            Some("Then prose.")
        );
    }
}
