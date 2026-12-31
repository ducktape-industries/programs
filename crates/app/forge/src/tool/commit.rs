//! forge_commit, answered by forge: files written whole, edited by span or copied from what forge
//! holds, and paths removed, over the parent tree or a 3-way merge, as one commit pushed as the
//! sender; a repository not there yet is created.
use forge_contract::tool::{CommitArgs, CopyArg, FileArg};
use std::collections::{BTreeMap, BTreeSet};

use crate::made_from::ThroughSquashes;
use crate::objects::{ObjectStore, ObjectWriter};
use crate::one_run::{self, Brings, File};
use crate::ops::refusal_of;
use crate::stages::Upload;
use crate::state::{load_bounds, load_ref};
use crate::{Bounds, Principal, Query, Reply, Repo, reads};
use ::program::{
    Ctx, Error, ExecCtx, HashKind, QueryCtx, all, capacity, code, invalid, not_found, stale,
    unauthorized, wrong_state,
};
use files_trait::{
    EntryInfo, Found, Node, Snapshot, Unopened, Which, asked_whole, listed, resolved, stat,
};
use forge_ci_contract::WORKFLOWS;
use gitcore::merge::{Base, Clash, Conflict};
use gitcore::walk::merge_bases;
use gitcore::wire::pktline::{self, Pkt};
use gitcore::{Hash, Kind, Link, Mode, Object, Oid, Signature, Tree, TreeEntry};
use identity_role::{AccountNumber, CallsAccount as _};
use serde_json::{Value, json};

use super::{ask, commit_of, named, revision};
use ::program::unexpected_reply;
use text_reads::edits::{applied, steps};

type Objects = BTreeMap<Oid, Object>;

fn kept(objects: &mut Objects, hash: Hash, kind: Kind, body: Vec<u8>) -> Result<Oid, Error> {
    let object = Object::new(kind, body);
    let id = object
        .id(hash)
        .map_err(|error| invalid(error.to_string()))?;
    objects.insert(id, object);
    Ok(id)
}

pub(crate) fn oid(hash: Hash, hex: &str) -> Result<Oid, Error> {
    Oid::from_hex(hash, hex)
        .map_err(|_| invalid(format!("{hex} is not an object id of this repository")))
}

pub(crate) fn found(ctx: &ExecCtx, name: &str) -> Result<Option<(Repo, Bounds)>, Error> {
    match ask(ctx, Query::Repo { repo: name.into() }) {
        Ok(Reply::Repo { repo, bounds, .. }) => Ok(Some((repo.repo, bounds))),
        Ok(other) => Err(unexpected_reply(crate::PROGRAM, "Repo", &other)),
        Err(missing) if missing.code == code::NOT_FOUND => Ok(None),
        Err(refused) => Err(refused),
    }
}

type Entries = BTreeMap<Vec<u8>, (Mode, Oid)>;

struct Reading<'a> {
    ctx: &'a ExecCtx,
    repo: &'a str,
    hash: Hash,
    bounds: &'a Bounds,
    made: &'a Objects,
}

impl Reading<'_> {
    fn entries(&self, at: Oid) -> Result<Entries, Error> {
        let tree = match self.made.get(&at) {
            Some(made) => Tree::parse(&made.body, self.hash).map_err(git_refusal)?,
            None => {
                let held = reads::by_hash(self.ctx, self.hash, self.bounds, self.bounds.tree_walk);
                held.tree(&held.tree_id(&at.to_hex())?)?
            }
        };
        Ok(tree
            .entries
            .into_iter()
            .map(|entry| (entry.name, (entry.mode, entry.id)))
            .collect())
    }

    fn entry(&self, at: Oid, path: &str) -> Result<Option<(Mode, Oid)>, Error> {
        let (dirs, name) = split(path)?;
        let mut entries = self.entries(at)?;
        for dir in dirs {
            entries = match entries.get(dir.as_bytes()) {
                Some((Mode::Directory, tree)) => self.entries(*tree)?,
                _ => return Ok(None),
            };
        }
        Ok(entries.get(name.as_bytes()).copied())
    }

    fn file(&self, at: Oid, path: &str) -> Result<(Mode, Oid), Error> {
        match self.entry(at, path)? {
            Some((mode @ (Mode::Regular | Mode::Executable), blob)) => Ok((mode, blob)),
            Some(_) => Err(invalid(format!("{path} is not a file"))),
            None => Err(not_found(format!("there is no file at {path} to edit"))),
        }
    }

    fn text(&self, id: Oid, path: &str) -> Result<String, Error> {
        let advice = "it can't be edited by span; write it whole";
        if let Some(made) = self.made.get(&id) {
            return String::from_utf8(made.body.clone())
                .map_err(|_| invalid(format!("{path} is not UTF-8 text: {advice}")));
        }
        super::text_of(self.ctx, self.hash, &id.to_hex(), path, advice)
    }
}

#[derive(Default)]
struct Edits {
    put: BTreeMap<Vec<u8>, (Mode, Oid)>,
    removed: BTreeSet<Vec<u8>>,
    below: BTreeMap<Vec<u8>, Edits>,
}

impl Edits {
    fn at(&mut self, dirs: &[&str]) -> &mut Edits {
        dirs.iter().fold(self, |edits, dir| {
            edits.below.entry(dir.as_bytes().to_vec()).or_default()
        })
    }
}

fn split(path: &str) -> Result<(Vec<&str>, &str), Error> {
    let parts: Vec<&str> = path.strip_prefix('/').unwrap_or(path).split('/').collect();
    let bad = |part: &&str| matches!(*part, "" | "." | ".." | ".git") || part.contains('\0');
    if parts.iter().any(bad) {
        return Err(invalid(format!(
            "{path:?} is not a file path inside a repository. To put a branch back as it was at a commit, give path \"\" with copy {{\"path\": \"\", \"rev\": <that commit's id>}}; to take everything another branch or repository holds, start a new branch from its commit id with from"
        )));
    }
    let (name, dirs) = parts.split_last().expect("a split yields a part");
    Ok((dirs.to_vec(), *name))
}

fn joined(dir: &str, name: &[u8]) -> String {
    let name = String::from_utf8_lossy(name);
    match dir {
        "" => name.into_owned(),
        dir => format!("{dir}/{name}"),
    }
}

fn rebuilt(
    reading: &Reading,
    dir: &str,
    mut entries: Entries,
    edits: Edits,
    objects: &mut Objects,
) -> Result<Option<Oid>, Error> {
    let Edits {
        put,
        removed,
        below,
    } = edits;
    let twice = |name: &[u8]| {
        invalid(format!(
            "{} is changed twice: combine its changes into one file entry",
            joined(dir, name)
        ))
    };
    for name in removed {
        if put.contains_key(&name) || below.contains_key(&name) {
            return Err(twice(&name));
        }
        if entries.remove(&name).is_none() {
            return Err(not_found(format!(
                "there is no {} to remove",
                joined(dir, &name)
            )));
        }
    }
    for (name, edits) in below {
        if put.contains_key(&name) {
            return Err(twice(&name));
        }
        let path = joined(dir, &name);
        let inside = match entries.get(&name) {
            None => Entries::new(),
            Some((Mode::Directory, tree)) => reading.entries(*tree)?,
            Some(_) => {
                return Err(invalid(format!(
                    "{path} is a file, not a directory: choose a directory or write directly to the file"
                )));
            }
        };
        match rebuilt(reading, &path, inside, edits, objects)? {
            Some(tree) => entries.insert(name, (Mode::Directory, tree)),
            None => entries.remove(&name),
        };
    }
    for (name, file) in put {
        let over_directory = matches!(entries.get(&name), Some((Mode::Directory, _)));
        if over_directory && file.0 != Mode::Directory {
            return Err(invalid(format!("{} is a directory", joined(dir, &name))));
        }
        entries.insert(name, file);
    }
    if entries.is_empty() {
        return Ok(None);
    }
    let tree = Tree {
        entries: entries
            .into_iter()
            .map(|(name, (mode, id))| TreeEntry { mode, name, id })
            .collect(),
    };
    kept(objects, reading.hash, Kind::Tree, tree.serialize()).map(Some)
}

fn signature(ctx: &ExecCtx, account: AccountNumber) -> Result<Signature, Error> {
    let name: String = (ctx.called(account)?)
        .chars()
        .filter(|c| !matches!(c, '<' | '>') && !c.is_control())
        .collect();
    let name = match name.trim() {
        "" => format!("account {account}"),
        name => name.to_owned(),
    };
    let env = ctx.env();
    Ok(Signature {
        name: name.into_bytes(),
        email: format!("{account}@{}", String::from_utf8_lossy(&env.chain_id)).into_bytes(),
        time: (env.time / 1000) as i64,
        offset_minutes: 0,
    })
}

pub(crate) fn request(old: Oid, new: Oid, branch: &[u8]) -> Vec<u8> {
    let mut line = format!("{old} {new} ").into_bytes();
    line.extend_from_slice(branch);
    line.extend_from_slice(b"\0report-status");
    let mut request = Vec::new();
    pktline::push(&mut request, &line);
    request.extend_from_slice(pktline::flush());
    request
}

fn set_ref(repo: &str, name: &str, commit: &str) -> String {
    format!(
        r#"{{"receive": {{"repo": "{repo}", "pack": null, "shallow": [], "refs": [{{"name": {{"utf8": "{name}"}}, "old": null, "new": "{commit}"}}]}}}}"#
    )
}

fn changes_something(
    ctx: &ExecCtx,
    repo: &str,
    new_branch: Option<&[u8]>,
    parent: &Oid,
    tree: &Oid,
) -> Result<(), Error> {
    if tree_of(&ObjectStore::new(ctx), parent)? != *tree {
        return Ok(());
    }
    let named = new_branch.map(String::from_utf8_lossy);
    let tag = match named.as_deref() {
        Some(branch) => branch.replacen("refs/heads/", "refs/tags/", 1),
        None => "refs/tags/<its name, like v1.0>".to_owned(),
    };
    let tag = set_ref(repo, &tag, &parent.to_hex());
    Err(invalid(format!(
        "the files stand so at {parent} already, so this commit changes nothing. To mark that commit, as a version, send this program's op {tag}: a tag stays there, and a branch, which refs/heads/ in its place makes, moves with what is committed to it"
    )))
}

fn is_no_branch(repo: &str, name: &str) -> String {
    let mark = set_ref(repo, name, "<the commit's full id>");
    match name.starts_with("refs/tags/") {
        true => format!(
            "{name} is a tag, and a commit goes on a branch. To mark a commit with it, send this program's op {mark}"
        ),
        false => format!("{name} is not a branch: a commit goes on a branch, under refs/heads/"),
    }
}

pub(crate) fn branch_ref(
    repo: &str,
    branch: Option<&str>,
    default: &[u8],
) -> Result<Vec<u8>, Error> {
    let Some(branch) = branch else {
        return Ok(default.to_vec());
    };
    let named_whole = branch.starts_with("refs/");
    if named_whole && !branch.starts_with("refs/heads/") {
        return Err(invalid(is_no_branch(repo, branch)));
    }
    let name = branch.strip_prefix("refs/heads/").unwrap_or(branch);
    let reference = format!("refs/heads/{name}").into_bytes();
    if !gitcore::server::valid_ref_name(&reference) {
        return Err(invalid(format!(
            "{branch:?} is not a branch name: use a valid branch name under refs/heads/"
        )));
    }
    Ok(reference)
}

#[derive(Clone)]
struct Put {
    path: String,
    mode: Mode,
    body: Body,
}

#[derive(Clone)]
enum Body {
    Bytes(Vec<u8>),
    Held(Oid),
}

fn file_mode(executable: bool) -> Mode {
    match executable {
        true => Mode::Executable,
        false => Mode::Regular,
    }
}

fn under(dir: &str, inside: &str) -> String {
    match dir.trim_matches('/') {
        "" => inside.to_owned(),
        dir => format!("{dir}/{inside}"),
    }
}

/// A file of files, whose bytes are still to be read. Until they are, what the commit would come to has it
/// under the id of nothing: only its path and mode are asked there.
#[derive(Clone)]
struct Unread {
    path: String,
    mode: Mode,
    source: String,
    found: Found,
    bytes: u64,
}

fn sourced(
    ctx: &QueryCtx,
    path: String,
    source: &str,
    at: Option<Snapshot>,
    gathered: &mut Gathered,
) -> Result<(), Error> {
    let source = match source.trim_end_matches('/') {
        "" => "/",
        trimmed => trimmed,
    };
    let Some((snapshot, entry)) = at.zip(stat(ctx, source, at)?) else {
        let read = at.map_or("files holds nothing yet".to_owned(), |id| {
            format!("at snapshot {}", abi::hex(id.id().digest()))
        });
        return Err(not_found(format!(
            "there is no file or directory at {source} in files ({read})"
        )));
    };
    if !matches!(entry.node, Node::Dir { .. }) {
        gathered.add(path, entry, snapshot);
        return Ok(());
    }
    let prefix = match source {
        "/" => "/".to_owned(),
        dir => format!("{dir}/"),
    };
    for entry in listed(ctx, Which::Beneath(prefix.clone()), at)? {
        let Some(inside) = entry.path.strip_prefix(&prefix) else {
            return Err(unexpected_reply(files_trait::NAME, "List", &entry.path));
        };
        gathered.add(under(&path, inside), entry, snapshot);
    }
    Ok(())
}

#[derive(Clone)]
struct Edited {
    path: String,
    steps: Vec<text_reads::edits::Step>,
}

#[derive(Clone)]
struct Copied {
    path: String,
    named: Named,
}

#[derive(Clone)]
enum Named {
    Copy(CopyArg),
    Blob { id: String, executable: bool },
}

#[derive(Clone)]
struct Gathered {
    puts: Vec<Put>,
    unread: Vec<Unread>,
    edited: Vec<Edited>,
    copied: Vec<Copied>,
}

impl Gathered {
    fn add(&mut self, path: String, entry: EntryInfo, snapshot: Snapshot) {
        match entry.node {
            Node::File { file, size, exec } => self.unread.push(Unread {
                path,
                mode: file_mode(exec),
                source: entry.path,
                found: Found { snapshot, file },
                bytes: size,
            }),
            Node::Symlink { target } => self.puts.push(Put {
                path,
                mode: Mode::Symlink,
                body: Body::Bytes(target.into_bytes()),
            }),
            Node::Dir { .. } => {}
        }
    }

    fn holds_nothing(&self) -> bool {
        self.puts.is_empty()
            && self.unread.is_empty()
            && self.edited.is_empty()
            && self.copied.is_empty()
    }

    // Asked before a byte is read: a run past its fuel only ends, and by then whoever signed the op has their
    // answer.
    fn admitted(&self, ctx: &ExecCtx, removed: &[String]) -> Result<(), Error> {
        let mut files = Vec::new();
        let mut besides: Vec<&str> = removed.iter().map(String::as_str).collect();
        for Put { path, body, .. } in &self.puts {
            match body {
                Body::Bytes(bytes) => files.push(File {
                    path,
                    bytes: bytes.len() as u64,
                }),
                Body::Held(_) => besides.push(path),
            }
        }
        files.extend(self.unread.iter().map(|file| File {
            path: &file.path,
            bytes: file.bytes,
        }));
        besides.extend(self.edited.iter().map(|edited| edited.path.as_str()));
        besides.extend(self.copied.iter().map(|copied| copied.path.as_str()));
        let most = load_bounds(ctx)?.max_object_size;
        if let Some(File { path, bytes }) = files.iter().find(|file| file.bytes > most) {
            return Err(capacity(format!(
                "{path} is {bytes} bytes; forge takes files of at most {most} bytes"
            )));
        }
        one_run::admit(ctx, &Brings { files, besides })
    }

    async fn read(&mut self, ctx: &Ctx) -> Result<(), Error> {
        let unread = std::mem::take(&mut self.unread);
        let asked = unread
            .iter()
            .map(|file| asked_whole(ctx, &file.source, file.found));
        let answered: Result<Vec<Unopened>, Error> = all(asked).await.into_iter().collect();
        for (file, answered) in unread.into_iter().zip(answered?) {
            self.puts.push(Put {
                path: file.path,
                mode: file.mode,
                body: Body::Bytes(answered.open(ctx)?),
            });
        }
        Ok(())
    }
}

fn gathered(
    ctx: &QueryCtx,
    files: Vec<FileArg>,
    snapshot_arg: &Option<String>,
) -> Result<Gathered, Error> {
    let named = snapshot_arg.as_deref().map(str::parse).transpose()?;
    let at = match files.iter().any(|file| file.source.is_some()) {
        true => resolved(ctx, named)?,
        false => named,
    };
    let mut gathered = Gathered {
        puts: Vec::new(),
        unread: Vec::new(),
        edited: Vec::new(),
        copied: Vec::new(),
    };
    for file in files {
        if let Some(edits) = file.edits {
            let alone = file.content.is_none()
                && file.source.is_none()
                && file.copy.is_none()
                && file.blob.is_none()
                && file.executable.is_none();
            if !alone {
                return Err(invalid(format!(
                    "{}: edits go alone; the file keeps its mode",
                    file.path
                )));
            }
            if edits.is_empty() {
                return Err(invalid(format!("{}: edits names no edit", file.path)));
            }
            gathered.edited.push(Edited {
                path: file.path,
                steps: steps(edits)?,
            });
            continue;
        }
        if file.executable.is_some() && (file.source.is_some() || file.copy.is_some()) {
            return Err(invalid(format!(
                "{}: executable goes with content or blob; a source or a copy keeps its mode",
                file.path
            )));
        }
        let executable = file.executable.unwrap_or(false);
        let path = file.path;
        match (file.content, file.source, file.copy, file.blob) {
            (Some(content), None, None, None) => gathered.puts.push(Put {
                path,
                mode: file_mode(executable),
                body: Body::Bytes(content.into_bytes()),
            }),
            (None, Some(source), None, None) => {
                sourced(ctx, path, &source, at, &mut gathered)?;
            }
            (None, None, Some(copy), None) => gathered.copied.push(Copied {
                path,
                named: Named::Copy(copy),
            }),
            (None, None, None, Some(id)) => gathered.copied.push(Copied {
                path,
                named: Named::Blob { id, executable },
            }),
            (None, None, None, None) => {
                return Err(invalid(format!(
                    "{path}: give content, source, copy, blob or edits"
                )));
            }
            _ => {
                return Err(invalid(format!(
                    "{path}: give only one of content, source, copy and blob"
                )));
            }
        }
    }
    Ok(gathered)
}

fn held_blob(ctx: &ExecCtx, hash: Hash, hex: &str) -> Result<Oid, Error> {
    let id = oid(hash, hex)?;
    match ctx.blob_stat(crate::blob_id_of(&id)) {
        Some(header) if header.kind == "blob" => Ok(id),
        Some(header) => Err(invalid(format!(
            "{hex} is a git {}, not a blob: copy a directory by its path",
            header.kind
        ))),
        None => Err(not_found(format!("forge holds no object {hex}"))),
    }
}

fn is_the_root(path: &str) -> bool {
    matches!(path.trim_end_matches('/'), "" | ".")
}

fn copied_from<'a>(
    ctx: &'a ExecCtx,
    target: &Reading<'a>,
    parent: Option<Oid>,
    copy: &'a CopyArg,
) -> Result<(Reading<'a>, Oid), Error> {
    let path = &copy.path;
    match copy.repo.as_deref().filter(|repo| *repo != target.repo) {
        None => {
            let at = match &copy.rev {
                Some(rev) => {
                    let rev = named(ctx, target.repo, rev)?;
                    oid(target.hash, &commit_of(ctx, target.repo, rev)?)?
                }
                None => parent.ok_or_else(|| {
                    not_found(format!(
                        "{} has no commit to copy {path} from: name a rev or another repo",
                        target.repo
                    ))
                })?,
            };
            let reading = Reading {
                ctx,
                repo: target.repo,
                hash: target.hash,
                bounds: target.bounds,
                made: target.made,
            };
            Ok((reading, at))
        }
        Some(repo) => {
            let Some((held, _)) = found(ctx, repo)? else {
                return Err(not_found(format!(
                    "there is no repository {repo} to copy from"
                )));
            };
            let hash = crate::hash_of(held.hash);
            if hash != target.hash {
                return Err(invalid(format!(
                    "{repo} and {} name objects by different hashes: copy between repositories of one hash",
                    target.repo
                )));
            }
            let rev = match &copy.rev {
                Some(rev) => named(ctx, repo, rev)?,
                None => crate::Revision::Ref(held.settings.head),
            };
            let at = oid(hash, &commit_of(ctx, repo, rev)?)?;
            let made = target.made;
            Ok((
                Reading {
                    ctx,
                    repo,
                    hash,
                    bounds: target.bounds,
                    made,
                },
                at,
            ))
        }
    }
}

fn copied_entry(
    ctx: &ExecCtx,
    target: &Reading,
    parent: Option<Oid>,
    copy: &CopyArg,
) -> Result<(Mode, Oid), Error> {
    let path = copy.path.trim_end_matches('/');
    let (reading, at) = copied_from(ctx, target, parent, copy)?;
    reading.entry(at, path)?.ok_or_else(|| {
        not_found(format!(
            "there is nothing at {path} in {} at {}",
            reading.repo,
            at.to_hex()
        ))
    })
}

fn copied_whole(
    ctx: &ExecCtx,
    target: &Reading,
    parent: Option<Oid>,
    copy: &CopyArg,
) -> Result<Entries, Error> {
    let (reading, at) = copied_from(ctx, target, parent, copy)?;
    if is_the_root(&copy.path) {
        return reading.entries(at);
    }
    match reading.entry(at, copy.path.trim_end_matches('/'))? {
        Some((Mode::Directory, tree)) => reading.entries(tree),
        _ => Err(invalid(format!(
            "what lands at the root is a directory, and {} is none in {} at {}",
            copy.path,
            reading.repo,
            at.to_hex()
        ))),
    }
}

struct Merged {
    rev: String,
    commit: Oid,
    tree: Oid,
    objects: Objects,
    conflicts: Vec<Conflict>,
    text_bytes: usize,
}

fn git_refusal(error: gitcore::Error) -> Error {
    match error {
        gitcore::Error::CapReached => capacity(
            "the merge reaches past forge's bounds (log_walk commits to the merge base, merge_cost per file): merge with git and push the result",
        ),
        gitcore::Error::MissingObject(id) => not_found(format!("forge holds no object {id}")),
        other => invalid(other.to_string()),
    }
}

fn bound(value: u64) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

fn tree_of(store: &ObjectStore, id: &Oid) -> Result<Oid, Error> {
    match gitcore::Objects::link(store, id).map_err(git_refusal)? {
        Some(Link::Commit(commit)) => Ok(commit.tree),
        Some(_) => Err(invalid(format!("{id} is not a commit"))),
        None => Err(not_found(format!("forge holds no object {id}"))),
    }
}

fn takes_a_commit_of(ctx: &ExecCtx, name: &str, repo: &Repo) -> Result<(), Error> {
    let sender = ctx.sender_account()?;
    crate::ops::unarchived(ctx, name)?;
    if crate::admits::admits(ctx, name, sender, crate::Right::Push)? {
        return Ok(());
    }
    if let Some(says) = crate::copies::lives_elsewhere(ctx, name)? {
        return Err(unauthorized(format!(
            "account {sender} may not push to {name}. {says}"
        )));
    }
    let owner = match repo.owner.account() {
        Some(owner) => format!("account {owner}"),
        None => "its owner".to_owned(),
    };
    let this_commit = r#"this very commit, as this program's op {"tool": {"commit": <the arguments you sent>}}, or to let you push from now on (the query Access says how)"#;
    let asked = ctx.env().ask_to_sign(&owner, this_commit);
    Err(unauthorized(format!(
        "account {sender} may not push to {name}, which is {owner}'s. {asked}. To suggest it as a change instead, commit to a repository of your own, with from the full id of the commit it goes on, and open a change into {name} from the commit that answers"
    )))
}

const MADE_WITH_IT: &str =
    "the repository, which is yours: you alone push to it, and everyone on this network reads it";

fn begun(ctx: &ExecCtx, name: &str, from: Option<&str>) -> Result<Repo, Error> {
    let sha256 = Hash::Sha256.zero().to_hex().len();
    let hash = match from.map(|from| (from, revision(from))) {
        Some((from, crate::Revision::Ref(_))) => {
            return Err(not_found(format!(
                "{name} is not there yet, so it has no {from} to start at: give from as a full commit id, which may be one of another repository"
            )));
        }
        Some((_, crate::Revision::Oid(commit))) if commit.len() == sha256 => HashKind::Sha256,
        _ => HashKind::Sha1,
    };
    let owner = Principal::Account(ctx.sender_account()?);
    crate::ops::begun(ctx, &owner, name, hash)
}

fn moves_by_a_commit(
    ctx: &ExecCtx,
    name: &str,
    repo: &Repo,
    branch: &[u8],
    head: Option<Oid>,
) -> Result<(), Error> {
    if head.is_none() {
        let nested = crate::ops::nested_with(ctx, name, branch)?;
        return nested.map_or(Ok(()), |why| Err(wrong_state(why)));
    }
    let only_merges = crate::line::moved_only_by_merges(ctx, name, repo, &[branch.to_vec()])?;
    if only_merges.is_empty() {
        return Ok(());
    }
    Err(wrong_state(format!(
        "{} of {name} is a protected branch, which only its merge line moves: commit to a branch of its own, and open a change into this one",
        String::from_utf8_lossy(branch)
    )))
}

fn merging(
    ctx: &ExecCtx,
    repo: &str,
    hash: Hash,
    bounds: &Bounds,
    (into, branch): (Option<Oid>, &[u8]),
    rev: &str,
) -> Result<Merged, Error> {
    let branch = String::from_utf8_lossy(branch);
    let Some(ours) = into else {
        return Err(not_found(format!(
            "{branch} has no commit for {rev} to merge into: start the branch with from"
        )));
    };
    let hex = match named(ctx, repo, rev).and_then(|rev| commit_of(ctx, repo, rev)) {
        Ok(hex) => hex,
        Err(missing) if missing.code == code::NOT_FOUND => {
            return Err(not_found(format!("there is no {rev} in {repo} to merge")));
        }
        Err(refused) => return Err(refused),
    };
    let theirs = oid(hash, &hex)?;
    match ctx.blob_stat(crate::blob_id_of(&theirs)) {
        Some(header) if header.kind == "commit" => {}
        Some(header) => {
            return Err(invalid(format!(
                "{rev} names a git {} ({hex}), not a commit: merge a branch, ref or commit id",
                header.kind
            )));
        }
        None => return Err(not_found(format!("forge holds no commit {hex} to merge"))),
    }
    let store = ObjectStore::new(ctx);
    let reach = crate::ops::reach(bounds);
    let history = ThroughSquashes::between(store.clone(), &[], &[ours, theirs], reach.walk)
        .map_err(git_refusal)?;
    let bases = merge_bases(&history, &[ours], &theirs, reach.walk).map_err(git_refusal)?;
    if bases == [theirs] {
        return Err(wrong_state(format!(
            "{branch} already holds {rev} ({hex}): there is nothing to merge"
        )));
    }
    let Some(base) = Base::of(&history, &bases, reach).map_err(git_refusal)? else {
        return Err(wrong_state(format!(
            "{branch} and {rev} share no history: there is no merge base to merge from"
        )));
    };
    let (ours, theirs_tree) = (tree_of(&store, &ours)?, tree_of(&store, &theirs)?);
    let merge = base
        .merge(&ours, &theirs_tree, reach)
        .map_err(git_refusal)?;
    Ok(Merged {
        rev: rev.to_owned(),
        commit: theirs,
        tree: merge.tree,
        objects: merge.objects,
        conflicts: merge.conflicts,
        text_bytes: bound(bounds.blob_bytes),
    })
}

fn settled(merged: &Merged, puts: &[Put], removed: &[String]) -> Result<(), Error> {
    let given: Vec<&str> = puts
        .iter()
        .map(|put| put.path.as_str())
        .chain(removed.iter().map(String::as_str))
        .map(|path| path.trim_matches('/'))
        .collect();
    let covered = |path: &str| {
        given.iter().any(|done| {
            let under = path
                .strip_prefix(done)
                .is_some_and(|rest| rest.starts_with('/'));
            path == *done || under
        })
    };
    let left: Vec<&Conflict> = merged
        .conflicts
        .iter()
        .filter(|conflict| !covered(&String::from_utf8_lossy(&conflict.path)))
        .collect();
    if left.is_empty() {
        return Ok(());
    }
    Err(wrong_state(crate::merge_conflict_message(
        "the merge leaves unresolved conflicts, so nothing was pushed; resolve these source ranges in files or remove their paths",
        left,
        merged.text_bytes,
    )))
}

fn holds_a_conflict_marker(body: &[u8]) -> bool {
    body.split(|byte| *byte == b'\n')
        .any(|line| matches!(line, b"<<<<<<< ours" | b">>>>>>> theirs"))
}

fn unmarked(ctx: &ExecCtx, merged: &Merged, puts: &[Put]) -> Result<(), Error> {
    let store = ObjectStore::new(ctx);
    let mut marked = Vec::new();
    for put in puts {
        let path = put.path.trim_matches('/');
        let clashed_in_lines = merged
            .conflicts
            .iter()
            .any(|conflict| conflict.clash == Clash::Lines && conflict.path == path.as_bytes());
        if !clashed_in_lines {
            continue;
        }
        let held;
        let body = match &put.body {
            Body::Bytes(bytes) => bytes.as_slice(),
            Body::Held(id) => {
                held = gitcore::Objects::get(&store, id).map_err(git_refusal)?;
                held.as_ref()
                    .map_or(&[][..], |object| object.body.as_slice())
            }
        };
        if holds_a_conflict_marker(body) {
            marked.push(path.to_owned());
        }
    }
    if marked.is_empty() {
        return Ok(());
    }
    Err(wrong_state(format!(
        "merging {} leaves conflict markers in {}, so nothing was pushed: replace each span from a <<<<<<< ours line to its >>>>>>> theirs line with the lines it should hold",
        merged.rev,
        marked.join(", ")
    )))
}

fn gone_by_the_merge(
    merged: Option<&Merged>,
    reading: &Reading,
    tree: Option<Oid>,
    path: &str,
) -> Result<bool, Error> {
    let (Some(merged), Some(tree)) = (merged, tree) else {
        return Ok(false);
    };
    let wanted = path.trim_matches('/').as_bytes();
    let clashed = merged
        .conflicts
        .iter()
        .any(|conflict| conflict.path == wanted);
    if !clashed {
        return Ok(false);
    }
    Ok(reading.entry(tree, path)?.is_none())
}

fn reached_from(
    hash: Hash,
    root: Oid,
    written: &Objects,
    mut merged: Objects,
) -> Result<Objects, Error> {
    let mut reached = Objects::new();
    let mut pending = vec![root];
    while let Some(id) = pending.pop() {
        let from_merge = merged.remove(&id);
        let Some(object) = from_merge.as_ref().or_else(|| written.get(&id)) else {
            continue;
        };
        if matches!(object.kind, Kind::Tree) {
            let tree = Tree::parse(&object.body, hash).map_err(git_refusal)?;
            pending.extend(tree.entries.into_iter().map(|entry| entry.id));
        }
        if let Some(object) = from_merge {
            reached.insert(id, object);
        }
    }
    Ok(reached)
}

fn bounded(bounds: &Bounds, objects: &Objects) -> Result<(), Error> {
    if objects.len() as u64 > bounds.max_objects {
        return Err(capacity(format!(
            "the commit makes {} git objects (a file or a changed directory is one each); forge takes at most {} in one push: commit fewer files at a time",
            objects.len(),
            bounds.max_objects
        )));
    }
    let most = bounds.max_object_size;
    let too_large = objects.values().find(|made| made.body.len() as u64 > most);
    match too_large {
        Some(Object { kind, body }) => Err(capacity(format!(
            "the commit makes a git {} of {} bytes; forge takes at most {most}",
            kind.as_str(),
            body.len()
        ))),
        None => Ok(()),
    }
}

/// What a commit comes to, short of its message. It is worked out before the files it takes from files are
/// read, so that what their bytes don't decide is refused with nothing read, and once more when they are in,
/// since rights and branches move while a run waits.
struct Composed {
    repo: Repo,
    is_new: bool,
    bounds: Bounds,
    branch: Vec<u8>,
    head: Option<Oid>,
    parent: Option<Oid>,
    merged: Option<Merged>,
    objects: Objects,
    tree: Oid,
    brings_a_workflow: bool,
}

fn composed(ctx: &ExecCtx, args: &CommitArgs, gathered: Gathered) -> Result<Composed, Error> {
    let Gathered {
        mut puts,
        unread,
        edited,
        copied,
    } = gathered;
    let remove = args.remove.as_deref().unwrap_or_default();
    let there = found(ctx, &args.repo)?;
    let is_new = there.is_none();
    let (repo, bounds) = match there {
        Some(held) => {
            takes_a_commit_of(ctx, &args.repo, &held.0)?;
            held
        }
        None => {
            let begun = begun(ctx, &args.repo, args.from.as_deref())?;
            (begun, load_bounds(ctx)?)
        }
    };
    let hash = crate::hash_of(repo.hash);
    let none = Objects::new();
    let reading = Reading {
        ctx,
        repo: &args.repo,
        hash,
        bounds: &bounds,
        made: &none,
    };
    let default = &repo.settings.head;
    let branch = branch_ref(&args.repo, args.branch.as_deref(), default)?;
    let head = load_ref(ctx, &args.repo, &branch, hash)?;
    let base = args.base.as_deref().map(|base| oid(hash, base));
    let moved_off = base.transpose()?.filter(|base| Some(*base) != head);
    if let Some(base) = moved_off {
        let at = head.map_or("no commit".to_owned(), |head| head.to_hex());
        return Err(stale(format!(
            "{} is at {at}, not at base {base}: read it again and commit on top",
            String::from_utf8_lossy(&branch)
        )));
    }
    let parent = match (&args.from, head) {
        (None, Some(head)) => Some(head),
        (None, None) => load_ref(ctx, &args.repo, default, hash)?,
        (Some(_), Some(head)) => {
            return Err(invalid(format!(
                "{} exists, at {head}; from only starts a new branch: omit from to commit on the existing branch or choose a new branch",
                String::from_utf8_lossy(&branch)
            )));
        }
        (Some(from), None) => {
            let at = commit_of(ctx, &args.repo, named(ctx, &args.repo, from)?)?;
            Some(oid(hash, &at)?)
        }
    };
    moves_by_a_commit(ctx, &args.repo, &repo, &branch, head)?;
    let merged = match &args.merge {
        Some(rev) => {
            let into = (parent, branch.as_slice());
            Some(merging(ctx, &args.repo, hash, &bounds, into, rev)?)
        }
        None => None,
    };
    let reading = Reading {
        made: merged.as_ref().map_or(&none, |merged| &merged.objects),
        ..reading
    };
    let base_tree = match &merged {
        Some(merged) => Some(merged.tree),
        None => parent,
    };
    puts.extend(unread.into_iter().map(|file| Put {
        path: file.path,
        mode: file.mode,
        body: Body::Held(hash.zero()),
    }));
    for Edited { path, steps } in edited {
        let Some(at) = base_tree else {
            return Err(not_found(format!("there is no file at {path} to edit")));
        };
        let (mode, blob) = reading.file(at, &path)?;
        let text = applied(reading.text(blob, &path)?, steps, &path)?;
        puts.push(Put {
            path,
            mode,
            body: Body::Bytes(text.into_bytes()),
        });
    }
    let mut whole = None;
    for Copied { path, named } in copied {
        let (mode, id) = match named {
            Named::Copy(copy) if is_the_root(&path) => {
                let is_not_alone = whole.is_some() || merged.is_some();
                if is_not_alone {
                    return Err(invalid(
                        "a copy onto the root puts the whole branch as it is there: give one, and no merge with it",
                    ));
                }
                whole = Some(copied_whole(ctx, &reading, parent, &copy)?);
                continue;
            }
            Named::Copy(copy) => copied_entry(ctx, &reading, parent, &copy)?,
            Named::Blob { id, executable } => (file_mode(executable), held_blob(ctx, hash, &id)?),
        };
        puts.push(Put {
            path,
            mode,
            body: Body::Held(id),
        });
    }
    if let Some(merged) = &merged {
        settled(merged, &puts, remove)?;
        unmarked(ctx, merged, &puts)?;
    }
    let brings_a_workflow = puts.iter().any(|put| {
        let inside = put.path.trim_start_matches('/').strip_prefix(WORKFLOWS);
        inside.is_some_and(|name| name.starts_with('/'))
    });
    let mut objects = Objects::new();
    let mut edits = Edits::default();
    for Put { path, mode, body } in puts {
        let (dirs, name) = split(&path)?;
        let blob = match body {
            Body::Bytes(bytes) => kept(&mut objects, hash, Kind::Blob, bytes)?,
            Body::Held(id) => id,
        };
        if edits
            .at(&dirs)
            .put
            .insert(name.into(), (mode, blob))
            .is_some()
        {
            return Err(invalid(format!(
                "{path} is written twice: combine its changes into one file entry"
            )));
        }
    }
    for path in remove {
        if gone_by_the_merge(merged.as_ref(), &reading, base_tree, path)? {
            continue;
        }
        let (dirs, name) = split(path)?;
        edits.at(&dirs).removed.insert(name.into());
    }
    let root = match (whole, base_tree) {
        (Some(copied), _) => copied,
        (None, Some(tree)) => reading.entries(tree)?,
        (None, None) => Entries::new(),
    };
    let tree = match rebuilt(&reading, "", root, edits, &mut objects)? {
        Some(tree) => tree,
        None => kept(&mut objects, hash, Kind::Tree, Vec::new())?,
    };
    Ok(Composed {
        repo,
        is_new,
        bounds,
        branch,
        head,
        parent,
        merged,
        objects,
        tree,
        brings_a_workflow,
    })
}

pub(crate) struct Commit;

impl Commit {
    pub(crate) async fn run(ctx: &Ctx, mut args: CommitArgs) -> Result<Value, Error> {
        let files = std::mem::take(&mut args.files);
        let remove = args.remove.as_deref().unwrap_or_default();
        let changes_nothing = args.merge.is_none() && files.is_empty() && remove.is_empty();
        if changes_nothing {
            return Err(invalid(
                "a commit writes or removes at least one file, or merges another commit",
            ));
        }
        let mut gathered = gathered(ctx, files, &args.snapshot)?;
        let sources_change_nothing =
            args.merge.is_none() && gathered.holds_nothing() && remove.is_empty();
        if sources_change_nothing {
            return Err(invalid(
                "the sources hold no files and nothing is removed, so the commit changes nothing",
            ));
        }
        gathered.admitted(ctx, remove)?;
        if !gathered.unread.is_empty() {
            composed(ctx, &args, gathered.clone())?;
            gathered.read(ctx).await?;
        }
        let Composed {
            repo,
            is_new,
            bounds,
            branch,
            head,
            parent,
            merged,
            mut objects,
            tree,
            brings_a_workflow,
        } = composed(ctx, &args, gathered)?;
        let hash = crate::hash_of(repo.hash);
        let makes_nothing_else = merged.is_none() && !is_new;
        if let Some(parent) = parent.filter(|_| makes_nothing_else) {
            let new_branch = head.is_none().then_some(branch.as_slice());
            changes_something(ctx, &args.repo, new_branch, &parent, &tree)?;
        }
        let author = signature(ctx, ctx.sender_account()?)?;
        let mut message = args.message.into_bytes();
        if !message.ends_with(b"\n") {
            message.push(b'\n');
        }
        let second = merged.as_ref().map(|merged| merged.commit);
        if let Some(merged) = merged {
            let reached = reached_from(hash, tree, &objects, merged.objects)?;
            objects.extend(reached);
        }
        let commit = gitcore::Commit {
            tree,
            parents: parent.into_iter().chain(second).collect(),
            author: author.clone(),
            committer: author,
            extra: Vec::new(),
            message,
        };
        let commit = kept(&mut objects, hash, Kind::Commit, commit.serialize())?;
        bounded(&bounds, &objects)?;

        if is_new {
            let create = crate::Op::Create {
                repo: args.repo.clone(),
                hash: repo.hash,
            };
            crate::program::ran(ctx, create)?;
        }
        let mut written = ObjectWriter::new(ctx, hash);
        written.make(objects).map_err(refusal_of)?;
        let by = &Principal::Account(ctx.sender_account()?);
        let upload = Upload {
            by,
            repo: &args.repo,
        };
        written.flush(Some(&upload), false)?;
        let old = head.unwrap_or_else(|| hash.zero());
        let repo_name = args.repo.clone();
        let push = crate::Op::Push {
            repo: args.repo,
            request: request(old, commit, &branch),
            pack: None,
        };
        let output = crate::program::ran(ctx, push)?.unwrap_or_default();
        let (commit, parent) = (commit.to_hex(), parent.map(|parent| parent.to_hex()));
        let second = second.map(|second| second.to_hex());
        let mut said = reported(&output, &commit, parent.as_deref(), second.as_deref())?;
        if is_new {
            said["created"] = json!(MADE_WITH_IT);
        }
        if brings_a_workflow && let Some(why) = crate::checks::unstarted(ctx, &repo_name)? {
            said["checks"] = json!(why);
        }
        Ok(said)
    }
}

fn reported(
    output: &[u8],
    commit: &str,
    parent: Option<&str>,
    merged: Option<&str>,
) -> Result<Value, Error> {
    let branch = moved(output)?;
    let mut said = json!({ "ok": true, "pushed": branch, "commit": commit, "parent": parent });
    if let Some(merged) = merged {
        said["merged"] = json!(merged);
    }
    Ok(said)
}

pub(crate) fn moved(output: &[u8]) -> Result<String, Error> {
    let lines = pktline::Reader::new(output).filter_map(|pkt| match pkt {
        Ok(Pkt::Data(data)) => Some(String::from_utf8_lossy(pktline::strip_newline(data))),
        _ => None,
    });
    for line in lines {
        if let Some(branch) = line.strip_prefix("ok ") {
            return Ok(branch.to_owned());
        }
        match line.strip_prefix("unpack ") {
            Some("ok") => {}
            Some(refused) => {
                return Err(capacity(format!(
                    "forge took none of the commit: {refused}; commit fewer or smaller files at a time"
                )));
            }
            None => return Err(stale(format!("forge did not move the branch: {line}"))),
        }
    }
    Err(unexpected_reply(
        crate::PROGRAM,
        "Push",
        &String::from_utf8_lossy(output),
    ))
}
