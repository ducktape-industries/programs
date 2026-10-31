//! The reads and writes of pages in duckfs: the tree of pages under each place, a page whole at
//! one snapshot, who reads and every account's name, and a page's commit over the snapshot it was
//! read at.
use std::sync::Arc;

use files::{BlobId, Change, Content, PageRequest};
use view::methods::{BlobBody, NewBlob, PutBlobs, Submit, Submitted};
use view::prelude::*;

use crate::doc::Opened;
use crate::inline::Names;

pub(crate) const SHARED: &str = "/shared/pages";

/// One page or folder of pages found under a place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Found {
    pub(crate) path: String,
    pub(crate) folder: bool,
}

pub(crate) fn home(name: &str) -> String {
    format!("/home/{name}/pages")
}

pub(crate) fn is_page(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".md")
}

pub(crate) async fn tree(host: Host, place: String) -> Result<Vec<Found>, Error> {
    let mut found = Vec::new();
    let mut after = None;
    let prefix = format!("{place}/");
    loop {
        let (_, page) = host
            .query(files::ask::Find {
                prefix: prefix.clone(),
                at: None,
                page: PageRequest {
                    after,
                    ..PageRequest::every()
                },
            })
            .await?;
        found.extend(page.items.into_iter().filter_map(|entry| {
            let folder = matches!(entry.node, files::Node::Dir { .. });
            (folder | is_page(&entry.path)).then_some(Found {
                path: entry.path,
                folder,
            })
        }));
        match page.next {
            Some(next) => after = Some(next),
            None => return Ok(found),
        }
    }
}

pub(crate) async fn read(host: Host, path: String) -> Result<Option<Opened>, Error> {
    let (snapshot, entry) = host
        .query(files::ask::Stat {
            path: path.clone(),
            at: None,
        })
        .await?;
    let Some(entry) = entry else {
        return Ok(None);
    };
    let files::Node::File { size, exec, file } = entry.node else {
        return Ok(None);
    };
    let bytes = whole(&host, &path, snapshot, size).await?;
    let text =
        String::from_utf8(bytes).map_err(|_| Error::new("not_text", crate::words::NOT_TEXT))?;
    Ok(Some(Opened {
        path,
        snapshot,
        file: Some(file),
        text,
        exec,
        meta: entry.meta,
    }))
}

pub(crate) async fn file_at(
    host: Host,
    path: String,
) -> Result<(Option<BlobId>, Option<BlobId>), Error> {
    let (snapshot, entry) = host.query(files::ask::Stat { path, at: None }).await?;
    let file = match entry.map(|entry| entry.node) {
        Some(files::Node::File { file, .. }) => Some(file),
        _ => None,
    };
    Ok((snapshot, file))
}

async fn whole(host: &Host, path: &str, at: Option<BlobId>, size: u64) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::with_capacity(size as usize);
    while (bytes.len() as u64) < size {
        let contents = host
            .query(files::ask::Read {
                path: path.to_owned(),
                at,
                offset: bytes.len() as u64,
                len: size - bytes.len() as u64,
            })
            .await?;
        let empty = contents.bytes.is_empty();
        bytes.extend(contents.bytes);
        if contents.eof | empty {
            break;
        }
    }
    Ok(bytes)
}

pub(crate) async fn picture(host: Host, path: String) -> Result<Option<Arc<Image>>, Error> {
    let (snapshot, entry) = host
        .query(files::ask::Stat {
            path: path.clone(),
            at: None,
        })
        .await?;
    let Some(files::Node::File { size, .. }) = entry.map(|entry| entry.node) else {
        return Ok(None);
    };
    let bytes = whole(&host, &path, snapshot, size).await?;
    Ok(view::picture::picture_format(&bytes)
        .map(|format| Arc::new(Image::from_bytes(format, bytes))))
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
    Ok(accounts
        .into_iter()
        .map(|account| (account.number, account.card.name))
        .collect())
}

/// Why a save did not land: the file is to be read again (it moved on, or the answer was lost).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Refused {
    Moved,
    Other(Error),
}

pub(crate) async fn save(
    host: Host,
    opened: Opened,
    text: String,
    message: String,
) -> Result<(), Refused> {
    let size = text.len() as u64;
    let blobs: Vec<NewBlob> = text
        .as_bytes()
        .chunks(files::CHUNK_SIZE as usize)
        .map(|chunk| NewBlob {
            kind: files::CHUNK.into(),
            body: BlobBody::Bytes(chunk.to_vec()),
        })
        .collect();
    let chunks = match blobs.is_empty() {
        true => Vec::new(),
        false => host
            .put(PutBlobs { blobs })
            .await
            .map_err(Refused::Other)?
            .into_iter()
            .map(BlobId::Sha256)
            .collect(),
    };
    let op = files::Op::Commit {
        base: opened.snapshot,
        message,
        changes: vec![Change::Put {
            path: opened.path,
            exec: opened.exec,
            meta: opened.meta,
            content: Content::Chunks { size, chunks },
        }],
    };
    let answer: Result<Submitted, Error> = host.ask::<Submit<files::Files>>(op).await;
    match answer {
        Ok(Submitted::Applied { .. }) => Ok(()),
        Ok(Submitted::InDoubt { .. }) => Err(Refused::Moved),
        Ok(Submitted::Refused { refusal, .. }) => Err(refused(refusal)),
        Err(refusal) => Err(refused(refusal)),
    }
}

fn refused(refusal: Error) -> Refused {
    match refusal.code == files::code::STALE {
        true => Refused::Moved,
        false => Refused::Other(refusal),
    }
}

pub(crate) async fn save_merging(
    host: Host,
    mut opened: Opened,
    mut text: String,
    message: String,
    names: Names,
) -> Result<(usize, String), Error> {
    let mut conflicts = 0;
    loop {
        match save(host.clone(), opened.clone(), text.clone(), message.clone()).await {
            Ok(()) => return Ok((conflicts, text)),
            Err(Refused::Other(refusal)) => return Err(refusal),
            Err(Refused::Moved) => {
                let path = opened.path.clone();
                let now = read(host.clone(), path.clone()).await?.unwrap_or(Opened {
                    path,
                    ..Opened::default()
                });
                if now.text == text {
                    return Ok((conflicts, text));
                }
                let (merged, both) = crate::doc::merge_text(&opened.text, &text, &now.text, &names);
                conflicts += both;
                text = merged;
                opened = now;
            }
        }
    }
}

pub(crate) fn new_page(folder: &str, taken: &[String]) -> String {
    let free = |name: &str| !taken.iter().any(|path| path == name);
    let first = format!("{folder}/untitled.md");
    if free(&first) {
        return first;
    }
    (2..)
        .map(|number| format!("{folder}/untitled-{number}.md"))
        .find(|path| free(path))
        .unwrap_or(first)
}

pub(crate) fn sub_folder(page: &str) -> String {
    page.strip_suffix(".md").unwrap_or(page).to_owned()
}
