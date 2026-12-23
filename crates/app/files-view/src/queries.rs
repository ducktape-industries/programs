//! Typed reads of `files`, its roots (its entry's params in the programs role), ownership and
//! identity. A folder and a path are read at the head by the queries that name no snapshot, so a
//! commit elsewhere moves nothing here; a file is read as its object's blobs, which never change.
use std::sync::Arc;

use files_contract::{BlobId, EntryRow, PageRequest};
use policy_view::item;
use view::prelude::*;

use crate::policies::guard_item;
use crate::sealed::Protection;
use crate::sealing::{At, Device};
use crate::state::{
    Drawn, Folder, Guard, HISTORY_PAGE, History, Names, Opened, PREVIEW, ROOT, Snapshot,
};
use view::file_preview::Shows;

pub(crate) async fn folder(
    host: Host,
    path: String,
    clear: String,
    reader: Option<u64>,
    device: Option<Device>,
) -> Result<Folder, Error> {
    if let Some(sealed) = Protection::at(&host, reader, &path, &clear).await? {
        let listed = crate::sealing::folder(&host, device.as_ref(), &sealed, &path).await?;
        let guard = guard(&host, sealed.folder(), reader).await?;
        return Ok(Folder {
            path,
            base: listed.base,
            entries: Arc::new(listed.entries),
            guard,
            sealed: Some(listed.seal),
        });
    }
    let base = base(&host, &path).await?;
    let mut entries = host
        .query_all(|after| files_contract::ask::Folder {
            path: path.clone(),
            page: PageRequest {
                after,
                ..PageRequest::every()
            },
        })
        .await?;
    entries.sort_by_key(|entry| !matches!(entry.node, files_contract::NodeRow::Dir { .. }));
    let guard = guard(&host, &path, reader).await?;
    Ok(Folder {
        path,
        base,
        entries: Arc::new(entries),
        guard,
        sealed: None,
    })
}

async fn guard(host: &Host, path: &str, reader: Option<u64>) -> Result<Option<Guard>, Error> {
    if path == ROOT {
        return Ok(None);
    }
    let at = host
        .query(files_contract::ask::Guarded {
            path: path.to_owned(),
        })
        .await?;
    let owner = host
        .query(files_contract::ask::Owner {
            path: path.to_owned(),
        })
        .await?;
    let admits = match &at {
        Some(at) => {
            let reader = reader.map(ownership_contract::Party::Account);
            let standing = item::standing(host.clone(), guard_item(at), reader).await?;
            standing.admits
        }
        None => None,
    };
    Ok(Some(Guard { at, admits, owner }))
}

pub(crate) async fn entry(
    host: Host,
    path: String,
    clear: String,
    reader: Option<u64>,
    device: Option<Device>,
) -> Result<At, Error> {
    if let Some(sealed) = Protection::at(&host, reader, &path, &clear).await? {
        return crate::sealing::entry(&host, device.as_ref(), &sealed, &path).await;
    }
    let entry = open_entry(&host, path).await?;
    Ok(entry.map_or(At::Nothing, At::Entry))
}

async fn open_entry(host: &Host, path: String) -> Result<Option<EntryRow>, Error> {
    let paths = vec![path];
    let entries = host.query(files_contract::ask::Entries { paths }).await?;
    Ok(entries.into_iter().next().flatten())
}

pub(crate) async fn base(host: &Host, stored: &str) -> Result<Option<BlobId>, Error> {
    if stored == ROOT {
        return Ok(None);
    }
    let path = stored.to_owned();
    let commit = host.query(files_contract::ask::LastChange { path }).await?;
    Ok(commit.map(|commit| commit.id))
}

pub(crate) async fn file(
    host: Host,
    (path, clear): (String, String),
    reader: Option<u64>,
    kept: Option<(BlobId, Drawn)>,
    device: Option<Device>,
    shows: Shows,
) -> Result<Opened, Error> {
    if let Some(sealed) = Protection::at(&host, reader, &path, &clear).await? {
        return sealed_file(&host, path, reader, kept, device, &sealed, shows).await;
    }
    open_file(&host, &path, reader, kept, shows).await
}

async fn sealed_file(
    host: &Host,
    path: String,
    reader: Option<u64>,
    kept: Option<(BlobId, Drawn)>,
    device: Option<Device>,
    sealed: &Protection,
    shows: Shows,
) -> Result<Opened, Error> {
    let found = crate::sealing::file(host, device.as_ref(), sealed, &path, kept, shows).await?;
    let (base, entry, bytes, whole, drawn) = match found {
        Some((base, entry, bytes, whole, drawn)) => (base, Some(entry), bytes, whole, drawn),
        None => (None, None, Vec::new(), true, None),
    };
    let guard = match entry {
        Some(_) => guard(host, sealed.folder(), reader).await?,
        None => None,
    };
    let mut opened = Opened {
        path,
        base,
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
    };
    opened.read_doc();
    Ok(opened)
}

async fn open_file(
    host: &Host,
    path: &str,
    reader: Option<u64>,
    kept: Option<(BlobId, Drawn)>,
    shows: Shows,
) -> Result<Opened, Error> {
    let base = base(host, path).await?;
    let entry = open_entry(host, path.to_owned()).await?;
    let (bytes, whole, drawn, chunks) = match entry.as_ref().map(|entry| &entry.node) {
        Some(files_contract::NodeRow::File { file, .. }) => {
            let held = file_reads::whole(host, file).await?;
            let first = file_reads::range(host, file, 0, PREVIEW).await?;
            let whole = first.len() as u64 == held.size;
            let drawn = match Drawn::kept_for(kept, file) {
                Some(kept) => Some(kept),
                None => drawn_of(host, file, path, &first, whole, shows).await?,
            };
            (first, whole, drawn, chunks_of(&held))
        }
        _ => (Vec::new(), true, None, None),
    };
    let guard = match entry {
        Some(_) => guard(host, path, reader).await?,
        None => None,
    };
    let mut opened = Opened {
        path: path.to_owned(),
        base,
        entry,
        bytes,
        whole,
        drawn,
        guard,
        doc: None,
        chunks,
        sealed: None,
    };
    opened.read_doc();
    Ok(opened)
}

pub(crate) async fn head(host: &Host, file: &BlobId) -> Result<(Vec<u8>, bool), Error> {
    let held = file_reads::spans(host, file, 0, PREVIEW).await?;
    let first = file_reads::held(host, &held).await?;
    let whole = first.len() as u64 == held.size;
    Ok((first, whole))
}

fn chunks_of(held: &files_contract::Spans) -> Option<Vec<[u8; 32]>> {
    (held.spans.iter())
        .map(|span| match span.blob {
            BlobId::Sha256(digest) => Some(digest),
            BlobId::Sha1(_) => None,
        })
        .collect()
}

async fn drawn_of(
    host: &Host,
    file: &BlobId,
    path: &str,
    first: &[u8],
    whole: bool,
    shows: Shows,
) -> Result<Option<Drawn>, Error> {
    let wants_all = Drawn::wants_all(path, first, whole, shows);
    if !wants_all {
        return Ok(None);
    }
    let read = first.len() as u64;
    let rest = match whole {
        true => Vec::new(),
        false => file_reads::range(host, file, read, u64::MAX).await?,
    };
    Ok(Drawn::of(path, [first, rest.as_slice()].concat(), shows))
}

pub(crate) async fn history(host: Host) -> Result<History, Error> {
    let newest = host
        .query(files_contract::ask::History {
            page: PageRequest::first(HISTORY_PAGE),
        })
        .await?;
    Ok(History {
        snapshots: newest.items,
        older: newest.next.is_some(),
    })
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

pub(crate) async fn card(
    host: Host,
    number: u64,
) -> Result<Option<identity_contract::Account>, Error> {
    host.query(identity_contract::ask::Get { number }).await
}

pub(crate) async fn names(host: Host) -> Result<Names, Error> {
    let accounts = host
        .query_all(|after| identity_contract::ask::List {
            page: identity_contract::PageRequest {
                after,
                ..identity_contract::PageRequest::every()
            },
        })
        .await?;
    let names = accounts
        .into_iter()
        .map(|account| (account.number, account.card.name))
        .collect();
    Ok(Names(names))
}

pub(crate) async fn roots(host: Host) -> Result<files_contract::paths::Roots, Error> {
    let (_, entry) = host
        .query(programs_contract::ask::Program(
            files_contract::PROGRAM.into(),
        ))
        .await?;
    let params = entry.map(|entry| entry.params).unwrap_or_default();
    files_contract::paths::Roots::of(&params)
        .map_err(|refusal| view::host::malformed(refusal.message))
}
