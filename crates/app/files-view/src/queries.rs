//! Typed reads of `files`, its roots (its entry's params in the programs role), ownership and
//! identity. A folder is read at the snapshot its first answer names and restarts at the head when
//! that is pruned; a file is read as its object's blobs, which never change.
use std::sync::Arc;

use files::{BlobId, PageRequest};
use policy_view::item;
use view::prelude::*;

use crate::policies::guard_item;
use crate::sealed::Protection;
use crate::sealing::Device;
use crate::state::{Folder, Guard, HISTORY_PAGE, History, Names, Opened, PREVIEW, ROOT, Snapshot};
use view::file_preview::{Shows, drawn_format};

pub(crate) async fn folder(
    host: Host,
    path: String,
    reader: Option<u64>,
    device: Option<Device>,
) -> Result<Folder, Error> {
    if let Some(sealed) = Protection::at(&host, reader, &path).await? {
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
    entries.sort_by_key(|entry| !matches!(entry.node, files::Node::Dir { .. }));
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

type Listed = (Option<BlobId>, Vec<files::EntryInfo>);

async fn listing(host: &Host, path: &str) -> Result<Result<Listed, Pruned>, Error> {
    let mut snapshot = None;
    let mut entries = Vec::new();
    let mut after = None;
    loop {
        let asked = host
            .query(files::ask::List {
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
    refusal.code == files::code::NOT_FOUND
}

async fn guard(host: &Host, path: &str, reader: Option<u64>) -> Result<Option<Guard>, Error> {
    if path == ROOT {
        return Ok(None);
    }
    let at = host
        .query(files::ask::Guarded {
            path: path.to_owned(),
        })
        .await?;
    let owner = host
        .query(files::ask::Owner {
            path: path.to_owned(),
        })
        .await?;
    let admits = match &at {
        Some(at) => {
            let reader = reader.map(ownership::Party::Account);
            let standing = item::standing(host.clone(), guard_item(at), reader).await?;
            standing.admits
        }
        None => None,
    };
    Ok(Some(Guard { at, admits, owner }))
}

pub(crate) async fn entry(host: Host, path: String) -> Result<Option<files::EntryInfo>, Error> {
    let (_, entry) = host.query(files::ask::Stat { path, at: None }).await?;
    Ok(entry)
}

pub(crate) async fn file(
    host: Host,
    path: String,
    reader: Option<u64>,
    kept: Option<(BlobId, Arc<Image>)>,
    device: Option<Device>,
    shows: Shows,
) -> Result<Opened, Error> {
    if let Some(sealed) = Protection::at(&host, reader, &path).await? {
        return sealed_file(&host, path, reader, device, &sealed, shows).await;
    }
    open_file(&host, &path, reader, kept, shows).await
}

async fn sealed_file(
    host: &Host,
    path: String,
    reader: Option<u64>,
    device: Option<Device>,
    sealed: &Protection,
    shows: Shows,
) -> Result<Opened, Error> {
    let found = crate::sealing::file(host, device.as_ref(), sealed, &path, PREVIEW).await?;
    let (snapshot, entry, bytes, whole) = match found {
        Some((snapshot, entry, bytes, whole)) => (snapshot, Some(entry), bytes, whole),
        None => (None, None, Vec::new(), true),
    };
    let guard = match entry {
        Some(_) => guard(host, sealed.folder(), reader).await?,
        None => None,
    };
    let picture = drawn_format(&bytes, shows)
        .filter(|_| whole)
        .map(|format| Arc::new(Image::from_bytes(format, bytes.clone())));
    let mut opened = Opened {
        path,
        snapshot,
        entry,
        bytes,
        whole,
        picture,
        guard,
        doc: None,
        schema: None,
        chunks: None,
    };
    opened.read_drawn();
    Ok(opened)
}

async fn open_file(
    host: &Host,
    path: &str,
    reader: Option<u64>,
    kept: Option<(BlobId, Arc<Image>)>,
    shows: Shows,
) -> Result<Opened, Error> {
    let (snapshot, entry) = host
        .query(files::ask::Stat {
            path: path.to_owned(),
            at: None,
        })
        .await?;
    let (bytes, whole, picture, chunks) = match entry.as_ref().map(|entry| &entry.node) {
        Some(files::Node::File { file, .. }) => {
            let object = file_object(host, file).await?;
            let first = range(host, &object, 0, PREVIEW.min(object.size)).await?;
            let whole = first.len() as u64 == object.size;
            let picture = match kept {
                Some((was, kept)) if was == *file => Some(kept),
                _ => picture_of(host, &object, &first, shows).await?,
            };
            (first, whole, picture, chunks_of(&object))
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
        picture,
        guard,
        doc: None,
        schema: None,
        chunks,
    };
    opened.read_drawn();
    Ok(opened)
}

pub(crate) async fn head(host: &Host, file: &BlobId) -> Result<(Vec<u8>, bool), Error> {
    let object = file_object(host, file).await?;
    let first = range(host, &object, 0, PREVIEW.min(object.size)).await?;
    let whole = first.len() as u64 == object.size;
    Ok((first, whole))
}

async fn file_object(host: &Host, file: &BlobId) -> Result<files::FileObj, Error> {
    let bytes = view::pictures::read_blob(host, file).await?;
    abi::decode(&bytes).map_err(|refusal| view::host::malformed(refusal.sentence))
}

fn chunks_of(object: &files::FileObj) -> Option<Vec<[u8; 32]>> {
    (object.chunks.iter())
        .map(|chunk| match chunk {
            BlobId::Sha256(digest) => Some(*digest),
            BlobId::Sha1(_) => None,
        })
        .collect()
}

async fn range(
    host: &Host,
    object: &files::FileObj,
    offset: u64,
    len: u64,
) -> Result<Vec<u8>, Error> {
    let pieces = (object.pieces(offset, len))
        .map_err(|index| view::host::malformed(format!("the file lacks chunk {index}")))?;
    let pieces = (pieces.into_iter()).map(|piece| (piece.chunk, piece.within, piece.take));
    view::pictures::read_pieces(host, pieces).await
}

async fn picture_of(
    host: &Host,
    object: &files::FileObj,
    first: &[u8],
    shows: Shows,
) -> Result<Option<Arc<Image>>, Error> {
    let Some(format) = drawn_format(first, shows) else {
        return Ok(None);
    };
    let read = first.len() as u64;
    let rest = match read < object.size {
        true => range(host, object, read, object.size - read).await?,
        false => Vec::new(),
    };
    let bytes = [first, rest.as_slice()].concat();
    Ok(Some(Arc::new(Image::from_bytes(format, bytes))))
}

pub(crate) async fn history(host: Host) -> Result<History, Error> {
    let newest = host
        .query(files::ask::History {
            page: PageRequest::first(HISTORY_PAGE),
        })
        .await?;
    let pins = host
        .query_all(|after| files::ask::Pins {
            page: PageRequest {
                after,
                ..PageRequest::every()
            },
        })
        .await?;
    Ok(History {
        snapshots: newest.items,
        older: newest.next.is_some(),
        pins,
    })
}

pub(crate) async fn snapshot(host: Host, id: BlobId) -> Result<Snapshot, Error> {
    let row = host.query(files::ask::Snapshot { id }).await?;
    let changes = match row.as_ref().and_then(|row| row.parent) {
        Some(from) => {
            host.query(files::ask::Diff {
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
        .query(identity::ask::Profile { number: account })
        .await?;
    Ok(profile.map(|profile| profile.name))
}

pub(crate) async fn names(host: Host) -> Result<Names, Error> {
    let accounts = host
        .query_all(|after| identity::ask::List {
            page: identity::PageRequest {
                after,
                ..identity::PageRequest::every()
            },
        })
        .await?;
    let names = accounts
        .into_iter()
        .map(|account| (account.number, account.card.name))
        .collect();
    Ok(Names(names))
}

pub(crate) async fn roots(host: Host) -> Result<files::paths::Roots, Error> {
    let (_, entry) = host
        .query(programs::ask::Program(files::PROGRAM.into()))
        .await?;
    let params = entry.map(|entry| entry.params).unwrap_or_default();
    files::paths::Roots::of(&params).map_err(|refusal| view::host::malformed(refusal.message))
}
