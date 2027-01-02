//! Typed reads of `files`, its roots (its entry's params in the programs role), ownership and
//! identity. A folder and a path are read at the head by the queries that name no snapshot, so a
//! commit elsewhere moves nothing here; a file is read as its object's blobs, which never change.
use std::collections::BTreeSet;
use std::sync::Arc;

use files_contract::{BlobId, EntryRow, NodeRow, PageRequest, SnapshotRow};
use policy_view::item;
use view::prelude::*;

use crate::policies::guard_item;
use crate::sealed::Protection;
use crate::sealing::{At, Device};
use crate::state::{
    Drawn, FOLDER_PAGE, Folder, Guard, HISTORY_PAGE, Marks, Opened, PREVIEW, ROOT, Snapshot,
};
use crate::zips;
use view::file_preview::Shows;
use view::host::malformed;

/// What a path holds, and how.
enum Holds<T> {
    InTheOpen(T),
    Under(Protection),
}

/// How the screen shows a path: how far down it is known to lie in the open, and whether it is shown unsealed.
#[derive(Clone)]
pub(crate) struct Shown {
    pub clear: String,
    pub unsealed: bool,
}

/// What `open` reads of `path`, unless it is sealed. A path shown unsealed is read beside the question
/// of what protects it, any other once that says nothing does.
async fn holds<T>(
    host: &Host,
    reader: Option<u64>,
    path: &str,
    shown: &Shown,
    open: impl Future<Output = Result<T, Error>>,
) -> Result<Holds<T>, Error> {
    if shown.unsealed {
        let (sealed, read) = futures::join!(Protection::at_once(host, reader, path), open);
        return match sealed? {
            Some(sealed) => Ok(Holds::Under(sealed)),
            None => read.map(Holds::InTheOpen),
        };
    }
    match Protection::at(host, reader, path, &shown.clear).await? {
        Some(sealed) => Ok(Holds::Under(sealed)),
        None => open.await.map(Holds::InTheOpen),
    }
}

pub(crate) async fn folder(
    host: Host,
    path: String,
    shown: Shown,
    reader: Option<u64>,
    device: Option<Device>,
    pages: usize,
) -> Result<Folder, Error> {
    let open =
        async { futures::try_join!(listed(&host, &path, pages), guard(&host, &path, reader)) };
    let (listed, guard) = match holds(&host, reader, &path, &shown, open).await? {
        Holds::InTheOpen(read) => read,
        Holds::Under(sealed) => {
            let read = futures::try_join!(
                crate::sealing::folder(&host, device.as_ref(), &sealed, &path),
                guard(&host, sealed.folder(), reader),
            );
            let (listed, guard) = read?;
            return Ok(Folder {
                path,
                base: listed.base,
                entries: Arc::new(listed.entries),
                pages,
                goes_on: false,
                guard,
                sealed: Some(listed.seal),
                marks: Default::default(),
            });
        }
    };
    Ok(Folder {
        path,
        base: listed.base,
        entries: Arc::new(listed.entries),
        pages,
        goes_on: listed.goes_on,
        guard,
        sealed: None,
        marks: Arc::new(listed.marks),
    })
}

struct Listed {
    base: Option<BlobId>,
    entries: Vec<EntryRow>,
    marks: Marks,
    goes_on: bool,
}

async fn listed(host: &Host, path: &str, pages: usize) -> Result<Listed, Error> {
    let base = base(host, path).await?;
    let (mut entries, mut marks) = (Vec::new(), Marks::default());
    let mut after = None;
    for _ in 0..pages {
        let asked = files_contract::ask::Listing {
            path: path.to_owned(),
            page: PageRequest::resume(after, FOLDER_PAGE),
        };
        let page = host.query(asked).await?;
        let of_the_page = marks_of(host, &page.items).await?;
        marks.sealed.extend(of_the_page.sealed);
        marks.lead_nowhere.extend(of_the_page.lead_nowhere);
        entries.extend(page.items);
        after = page.next;
        if after.is_none() {
            break;
        }
    }
    Ok(Listed {
        base,
        entries,
        marks,
        goes_on: after.is_some(),
    })
}

pub(crate) async fn marks_of(host: &Host, entries: &[EntryRow]) -> Result<Marks, Error> {
    let read = futures::try_join!(sealed_among(host, entries), led_nowhere(host, entries));
    let (sealed, lead_nowhere) = read?;
    Ok(Marks {
        sealed: sealed.into_iter().collect(),
        lead_nowhere,
    })
}

/// The links among `entries` that reach nothing. Files answer such a link as itself, where of any
/// other they answer what it leads to, and refuse all the paths for one that leads in a circle.
async fn led_nowhere(host: &Host, entries: &[EntryRow]) -> Result<BTreeSet<String>, Error> {
    let links = entries
        .iter()
        .filter(|entry| matches!(entry.node, NodeRow::Symlink { .. }));
    let paths: Vec<String> = links.map(|entry| entry.path.clone()).collect();
    if paths.is_empty() {
        return Ok(BTreeSet::new());
    }
    let asked = files_contract::ask::Entries {
        paths: paths.clone(),
    };
    let reached = match host.query(asked).await {
        Ok(reached) => reached,
        Err(refusal) if leads_in_a_circle(&refusal) => {
            let each = paths.iter().map(|path| reached_alone(host, path));
            futures::future::try_join_all(each).await?
        }
        Err(refusal) => return Err(refusal),
    };
    let leads_on = |entry: &EntryRow| !matches!(entry.node, NodeRow::Symlink { .. });
    let links = paths.into_iter().zip(reached);
    let dead = links.filter(|(_, reached)| !reached.as_ref().is_some_and(leads_on));
    Ok(dead.map(|(path, _)| path).collect())
}

async fn reached_alone(host: &Host, link: &str) -> Result<Option<EntryRow>, Error> {
    match open_entry(host, link.to_owned()).await {
        Err(refusal) if leads_in_a_circle(&refusal) => Ok(None),
        reached => reached,
    }
}

fn leads_in_a_circle(refusal: &Error) -> bool {
    refusal.code == "invalid_input"
}

async fn sealed_among(host: &Host, entries: &[EntryRow]) -> Result<Vec<String>, Error> {
    let folders = entries
        .iter()
        .filter(|entry| matches!(entry.node, NodeRow::Dir { .. }));
    let paths: Vec<String> = folders.map(|entry| entry.path.clone()).collect();
    if paths.is_empty() {
        return Ok(paths);
    }
    let asked = files_contract::ask::SealedTo {
        paths: paths.clone(),
    };
    let sealed = host.query(asked).await?;
    let sealed = paths.into_iter().zip(sealed);
    Ok(sealed.filter_map(|(path, to)| to.map(|_| path)).collect())
}

async fn guard(host: &Host, path: &str, reader: Option<u64>) -> Result<Option<Guard>, Error> {
    if path == ROOT {
        return Ok(None);
    }
    let path = path.to_owned();
    let read = futures::try_join!(
        host.query(files_contract::ask::Guarded { path: path.clone() }),
        host.query(files_contract::ask::Owner { path }),
    );
    let (at, owner) = read?;
    let admits = match &at {
        Some(at) => {
            let reader = reader.map(ownership_role::Party::Account);
            let standing = item::standing(host.clone(), guard_item(at), reader).await?;
            standing.admits
        }
        None => None,
    };
    Ok(Some(Guard { at, admits, owner }))
}

/// Where a link's path leads.
pub(crate) struct Linked {
    pub path: String,
    pub found: At,
    /// Whether it leads on to the links that show the file outside.
    pub to_its_links: bool,
}

/// What stands at the path of a link. One that ends in the name of the sheet of a file's links, where
/// nothing stands there itself, leads to that file.
pub(crate) async fn linked(
    host: Host,
    path: String,
    clear: String,
    reader: Option<u64>,
    device: Option<Device>,
) -> Result<Linked, Error> {
    let found = entry(&host, &path, &clear, reader, device.as_ref()).await?;
    let file = path.strip_suffix(shareable_view::SHEET);
    let file = file.and_then(|file| file.strip_suffix('/'));
    let file = file.filter(|_| matches!(found, At::Nothing));
    let Some(file) = file.map(str::to_owned) else {
        return Ok(Linked {
            path,
            found,
            to_its_links: false,
        });
    };
    let found = entry(&host, &file, &clear, reader, device.as_ref()).await?;
    Ok(Linked {
        path: file,
        found,
        to_its_links: true,
    })
}

async fn entry(
    host: &Host,
    path: &str,
    clear: &str,
    reader: Option<u64>,
    device: Option<&Device>,
) -> Result<At, Error> {
    if let Some(sealed) = Protection::at(host, reader, path, clear).await? {
        return crate::sealing::entry(host, device, &sealed, path).await;
    }
    let entry = open_entry(host, path.to_owned()).await?;
    Ok(entry.map_or(At::Nothing, At::Entry))
}

pub(crate) async fn open_entry(host: &Host, path: String) -> Result<Option<EntryRow>, Error> {
    let paths = vec![path];
    let entries = host.query(files_contract::ask::Entries { paths }).await?;
    Ok(entries.into_iter().next().flatten())
}

pub(crate) async fn base(host: &Host, stored: &str) -> Result<Option<BlobId>, Error> {
    if stored == ROOT {
        return Ok(None);
    }
    let commit = last_change(host, stored).await?;
    Ok(commit.map(|commit| commit.id))
}

pub(crate) async fn last_change(host: &Host, stored: &str) -> Result<Option<SnapshotRow>, Error> {
    let path = stored.to_owned();
    host.query(files_contract::ask::LastChange { path }).await
}

/// One reading of a file: who reads what, what an earlier reading of the same path drew, and whether
/// its code is on the screen.
pub(crate) struct Ask {
    pub path: String,
    pub shown: Shown,
    pub chain: String,
    pub reader: Option<u64>,
    pub device: Option<Device>,
    pub kept: Option<(BlobId, Drawn)>,
    pub shows: Shows,
    pub code: bool,
}

pub(crate) async fn file(host: Host, ask: Ask) -> Result<Opened, Error> {
    let open = open_file(&host, &ask);
    match holds(&host, ask.reader, &ask.path, &ask.shown, open).await? {
        Holds::InTheOpen(opened) => Ok(opened),
        Holds::Under(sealed) => sealed_file(&host, ask, &sealed).await,
    }
}

async fn sealed_file(host: &Host, ask: Ask, sealed: &Protection) -> Result<Opened, Error> {
    let Ask { path, kept, .. } = ask;
    let device = ask.device.as_ref();
    let found = crate::sealing::file(host, device, sealed, &path, kept, ask.shows).await?;
    let (changed, entry, bytes, whole, drawn) = match found {
        Some((changed, entry, bytes, whole, drawn)) => (changed, Some(entry), bytes, whole, drawn),
        None => (None, None, Vec::new(), true, None),
    };
    let guard = match entry {
        Some(_) => guard(host, sealed.folder(), ask.reader).await?,
        None => None,
    };
    let mut opened = Opened {
        path,
        changed,
        entry,
        bytes,
        whole,
        drawn,
        guard,
        doc: None,
        chunks: None,
        sealed: Some(crate::sealing::Seal {
            folder: sealed.folder().to_owned(),
            stands: crate::sealing::Stands::Open,
            company: sealed.company(),
            personal: sealed.personal(),
            newer: sealed.newer(host).await?,
        }),
        zip: None,
    };
    opened.read_doc();
    Ok(opened)
}

async fn open_file(host: &Host, ask: &Ask) -> Result<Opened, Error> {
    let path = ask.path.as_str();
    let changed = last_change(host, path).await?;
    let entry = open_entry(host, path.to_owned()).await?;
    let zip = match &entry {
        Some(_) => None,
        None => zips::over(host, path).await?,
    };
    if let Some((zip, holds)) = zip {
        return file_in_a_zip(host, ask, zip, holds).await;
    }
    let read = futures::try_join!(
        content(host, ask, entry.as_ref()),
        guard_of(host, path, entry.as_ref(), ask.reader),
    );
    let ((bytes, whole, drawn, chunks), guard) = read?;
    let mut opened = Opened {
        path: ask.path.clone(),
        changed,
        entry,
        bytes,
        whole,
        drawn,
        guard,
        doc: None,
        chunks,
        sealed: None,
        zip: None,
    };
    opened.read_doc();
    Ok(opened)
}

async fn file_in_a_zip(
    host: &Host,
    ask: &Ask,
    zip: String,
    holds: BlobId,
) -> Result<Opened, Error> {
    let link = crate::actions::link(&ask.chain, &ask.path)
        .ok_or_else(|| malformed(say!(which_network_this_is_has).to_owned()))?;
    let first = zips::read(host, &link, 0, PREVIEW).await?;
    let entry = first.as_ref().map(|(_, size)| EntryRow {
        path: ask.path.clone(),
        node: NodeRow::File {
            file: holds,
            size: *size,
            exec: false,
        },
        meta: Default::default(),
    });
    let (bytes, size) = first.unwrap_or_default();
    let whole = bytes.len() as u64 == size;
    let held = Held::InAZip(&link);
    let mut opened = Opened {
        drawn: drawn_of(host, ask, &holds, &held, (&bytes, whole)).await?,
        path: ask.path.clone(),
        changed: None,
        entry,
        bytes,
        whole,
        guard: None,
        doc: None,
        chunks: None,
        sealed: None,
        zip: Some(zip),
    };
    opened.read_doc();
    Ok(opened)
}

/// Where the bytes of a file are read.
enum Held<'a> {
    File(&'a BlobId),
    InAZip(&'a str),
}

impl Held<'_> {
    async fn from(&self, host: &Host, offset: u64) -> Result<Vec<u8>, Error> {
        match self {
            Held::File(file) => file_reads::range(host, file, offset, u64::MAX).await,
            Held::InAZip(link) => {
                let read = zips::read(host, link, offset, u64::MAX).await?;
                Ok(read.unwrap_or_default().0)
            }
        }
    }
}

type Content = (Vec<u8>, bool, Option<Drawn>, Option<Vec<[u8; 32]>>);

async fn content(host: &Host, ask: &Ask, entry: Option<&EntryRow>) -> Result<Content, Error> {
    let Some(NodeRow::File { file, .. }) = entry.map(|entry| &entry.node) else {
        return Ok((Vec::new(), true, None, None));
    };
    let held = file_reads::whole(host, file).await?;
    let first = file_reads::within(host, &held, 0, PREVIEW).await?;
    let whole = first.len() as u64 == held.size;
    let drawn = drawn_of(host, ask, file, &Held::File(file), (&first, whole)).await?;
    Ok((first, whole, drawn, chunks_of(&held)))
}

async fn guard_of(
    host: &Host,
    path: &str,
    entry: Option<&EntryRow>,
    reader: Option<u64>,
) -> Result<Option<Guard>, Error> {
    match entry {
        Some(_) => guard(host, path, reader).await,
        None => Ok(None),
    }
}

pub(crate) async fn head(host: &Host, file: &BlobId) -> Result<(Vec<u8>, bool), Error> {
    let held = file_reads::whole(host, file).await?;
    let first = file_reads::within(host, &held, 0, PREVIEW).await?;
    let whole = first.len() as u64 == held.size;
    Ok((first, whole))
}

fn chunks_of(held: &files_trait::Held) -> Option<Vec<[u8; 32]>> {
    (held.blobs().into_iter())
        .map(|blob| match blob {
            BlobId::Sha256(digest) => Some(digest),
            BlobId::Sha1(_) => None,
        })
        .collect()
}

async fn drawn_of(
    host: &Host,
    ask: &Ask,
    content: &BlobId,
    held: &Held<'_>,
    (first, whole): (&[u8], bool),
) -> Result<Option<Drawn>, Error> {
    if let Some(kept) = Drawn::kept_for(ask.kept.clone(), content) {
        return Ok(Some(kept));
    }
    let wants_all = Drawn::wants_all(&ask.path, first, whole, ask.shows, ask.code);
    if !wants_all {
        return Ok(None);
    }
    let rest = match whole {
        true => Vec::new(),
        false => held.from(host, first.len() as u64).await?,
    };
    Ok(Drawn::of(
        &ask.path,
        [first, rest.as_slice()].concat(),
        ask.shows,
    ))
}

pub(crate) async fn history(
    host: Host,
    after: Option<Vec<u8>>,
) -> Result<(Vec<SnapshotRow>, Option<Vec<u8>>), Error> {
    let page = PageRequest::resume(after, HISTORY_PAGE);
    let found = host.query(files_contract::ask::Commits { page }).await?;
    Ok((found.items, found.next))
}

pub(crate) async fn snapshot(host: Host, id: BlobId) -> Result<Snapshot, Error> {
    let row = host.query(files_contract::ask::Snapshot { id }).await?;
    let changes = match row.as_ref().and_then(|row| row.parent) {
        Some(from) => {
            host.query(files_contract::ask::Diff {
                from,
                to: id,
                prefix: String::new(),
            })
            .await?
        }
        None => Vec::new(),
    };
    Ok(Snapshot { id, row, changes })
}

pub(crate) async fn home(host: Host, account: u64) -> Result<Option<String>, Error> {
    let accounts = vec![account];
    let homes = host.query(files_contract::ask::Homes { accounts }).await?;
    Ok(homes.into_iter().next().flatten())
}

pub(crate) async fn roots(host: Host) -> Result<files_contract::paths::Roots, Error> {
    let (_, entry) = host
        .query(programs_role::ask::Program(files_contract::PROGRAM.into()))
        .await?;
    let params = entry.map(|entry| entry.params).unwrap_or_default();
    files_contract::paths::Roots::of(&params)
        .map_err(|refusal| view::host::malformed(refusal.message))
}
