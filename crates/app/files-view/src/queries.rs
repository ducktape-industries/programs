//! Typed reads of `files`, its roots (its entry's params in the programs role), ownership and
//! identity. A folder is read at the snapshot its first answer names and restarts at the head when
//! that is pruned; a file is read as its object's blobs, which never change.
use files_contract::{BlobId, PageRequest};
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
            snapshot: listed.snapshot,
            entries: listed.entries,
            guard,
            sealed: Some(listed.seal),
        });
    }
    let (snapshot, mut entries) = loop {
        if let Ok(read) = listing(&host, &path).await? {
            break read;
        }
    };
    entries.sort_by_key(|entry| !matches!(entry.node, files_contract::Node::Dir { .. }));
    let guard = guard(&host, &path, reader).await?;
    Ok(Folder {
        path,
        snapshot,
        entries,
        guard,
        sealed: None,
    })
}

struct Pruned;

type Listed = (Option<BlobId>, Vec<files_contract::EntryInfo>);

async fn listing(host: &Host, path: &str) -> Result<Result<Listed, Pruned>, Error> {
    let mut snapshot = None;
    let mut entries = Vec::new();
    let mut after = None;
    loop {
        let asked = host
            .query(files_contract::ask::List {
                path: path.to_owned(),
                at: snapshot,
                page: PageRequest {
                    after,
                    ..PageRequest::every()
                },
            })
            .await;
        let read_at_a_pruned_snapshot = snapshot.is_some() && asked.as_ref().is_err_and(pruned);
        if read_at_a_pruned_snapshot {
            return Ok(Err(Pruned));
        }
        let (at, page) = asked?;
        snapshot = at;
        entries.extend(page.items);
        match page.next {
            Some(next) => after = Some(next),
            None => return Ok(Ok((snapshot, entries))),
        }
    }
}

fn pruned(refusal: &Error) -> bool {
    refusal.code == files_contract::code::NOT_FOUND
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
    let (_, entry) = host
        .query(files_contract::ask::Stat { path, at: None })
        .await?;
    Ok(entry.map_or(At::Nothing, At::Entry))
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
    let (snapshot, entry, bytes, whole, drawn) = match found {
        Some((snapshot, entry, bytes, whole, drawn)) => {
            (snapshot, Some(entry), bytes, whole, drawn)
        }
        None => (None, None, Vec::new(), true, None),
    };
    let guard = match entry {
        Some(_) => guard(host, sealed.folder(), reader).await?,
        None => None,
    };
    let mut opened = Opened {
        path,
        snapshot,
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
    let (snapshot, entry) = host
        .query(files_contract::ask::Stat {
            path: path.to_owned(),
            at: None,
        })
        .await?;
    let (bytes, whole, drawn, chunks) = match entry.as_ref().map(|entry| &entry.node) {
        Some(files_contract::Node::File { file, .. }) => {
            let object = file_object(host, file).await?;
            let first = range(host, &object, 0, PREVIEW.min(object.size)).await?;
            let whole = first.len() as u64 == object.size;
            let drawn = match Drawn::kept_for(kept, file) {
                Some(kept) => Some(kept),
                None => drawn_of(host, &object, path, &first, whole, shows).await?,
            };
            (first, whole, drawn, chunks_of(&object))
        }
        _ => (Vec::new(), true, None, None),
    };
    let guard = match entry {
        Some(_) => guard(host, path, reader).await?,
        None => None,
    };
    let mut opened = Opened {
        path: path.to_owned(),
        snapshot,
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
    let object = file_object(host, file).await?;
    let first = range(host, &object, 0, PREVIEW.min(object.size)).await?;
    let whole = first.len() as u64 == object.size;
    Ok((first, whole))
}

async fn file_object(host: &Host, file: &BlobId) -> Result<files_contract::FileObj, Error> {
    let bytes = view::pictures::read_blob(host, file).await?;
    abi::decode(&bytes).map_err(|refusal| view::host::malformed(refusal.sentence))
}

fn chunks_of(object: &files_contract::FileObj) -> Option<Vec<[u8; 32]>> {
    (object.chunks.iter())
        .map(|chunk| match chunk {
            BlobId::Sha256(digest) => Some(*digest),
            BlobId::Sha1(_) => None,
        })
        .collect()
}

async fn range(
    host: &Host,
    object: &files_contract::FileObj,
    offset: u64,
    len: u64,
) -> Result<Vec<u8>, Error> {
    let pieces = (object.pieces(offset, len))
        .map_err(|index| view::host::malformed(format!("the file lacks chunk {index}")))?;
    let pieces = (pieces.into_iter()).map(|piece| (piece.chunk, piece.within, piece.take));
    view::pictures::read_pieces(host, pieces).await
}

async fn drawn_of(
    host: &Host,
    object: &files_contract::FileObj,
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
        false => range(host, object, read, object.size - read).await?,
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

pub(crate) async fn name(host: Host, account: u64) -> Result<Option<String>, Error> {
    let profile = host
        .query(identity_contract::ask::Profile { number: account })
        .await?;
    Ok(profile.map(|profile| profile.name))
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
