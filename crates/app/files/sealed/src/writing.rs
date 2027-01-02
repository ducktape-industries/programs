//! What is written of a sealed folder, beside what reads it: each file, folder, move and removal
//! below one as the changes files takes, each change of its readers as a commit carrying the key of
//! the epoch it leaves, and the folder's seal and close.
use std::collections::BTreeMap;

use error::Error;
use files_contract::{BlobId, Change, Content, Layout, NodeRow, Op, SealedState, ask};
use mls_groups::place_at;
use mls_view::mls_keys::{Ending, Keys};
use mls_view::{Plan, Target, mine_live, plan, targets_of};

use crate::crypt::{self, Secret};
use crate::segments::{self, SEGMENT};
use crate::{
    FilesHost, Folders, Held, NAME, Named, Opened, crypt_secret, fault, folder_of, nonce, place,
    readers, state,
};

pub trait WriteHost: FilesHost {
    fn chunk(&self, bytes: Vec<u8>) -> impl Future<Output = Result<BlobId, Error>>;
    fn landed(
        &self,
        op: Op,
        folder: &str,
        done: impl Fn(&SealedState) -> bool,
    ) -> impl Future<Output = Result<Option<SealedState>, Error>>;
}

pub trait Plain<H> {
    fn size(&self) -> u64;
    fn read(&self, host: &H, offset: u64, len: u64)
    -> impl Future<Output = Result<Vec<u8>, Error>>;
}

fn kinds(layout: &Layout) -> &'static [identity_contract::DeviceKind] {
    match layout {
        Layout::Company => &[
            identity_contract::DeviceKind::Person,
            identity_contract::DeviceKind::Node,
        ],
        Layout::Shared => &[identity_contract::DeviceKind::Person],
    }
}

/// The network's own computer among a folder's readers, with the key a secret for it is sealed to:
/// its device entry as it stands, where that is still the one it reads the folder by.
pub async fn node_of<H: FilesHost>(
    host: &H,
    sealed: &SealedState,
) -> Result<Option<(Vec<u8>, [u8; 32])>, Error> {
    for leaf in sealed.group.leaves.iter().flatten() {
        let asked = identity_contract::ask::DeviceEntry {
            key: leaf.device.clone(),
            program: files_contract::PROGRAM.into(),
        };
        let Some(record) = host.query(asked).await? else {
            continue;
        };
        let entry = record.entries.first();
        let live = entry.filter(|entry| entry.mls_signature_key == leaf.mls_signature_key);
        match (record.kind, live) {
            (identity_contract::DeviceKind::Node, Some(entry)) => {
                return Ok(Some((leaf.device.clone(), entry.agreement_key)));
            }
            _ => continue,
        }
    }
    Ok(None)
}

async fn seeded<H: FilesHost>(host: &H) -> Result<(), Error> {
    if !mls_member::random::seeded() {
        mls_member::random::seed(host.random32().await?);
    }
    Ok(())
}

async fn landed<H: WriteHost>(
    host: &H,
    op: Op,
    folder: &str,
    done: impl Fn(&SealedState) -> bool,
) -> Result<SealedState, Error> {
    let shown = host.landed(op, folder, done).await?;
    shown.ok_or_else(|| Error::new("wrong_state", "the folder's change did not land"))
}

async fn targets<H: FilesHost>(
    host: &H,
    sealed: &SealedState,
    kinds: &[identity_contract::DeviceKind],
) -> Result<BTreeMap<u64, Vec<Target>>, Error> {
    let accounts = readers(host, &sealed.folder).await?;
    targets_of::<Folders<H>>(host, &accounts, kinds).await
}

pub async fn waiting<H: FilesHost>(
    host: &H,
    sealed: &SealedState,
) -> Result<(Plan, BTreeMap<u64, Vec<Target>>), Error> {
    let targets = targets(host, sealed, kinds(&sealed.sealed.layout)).await?;
    let plan = plan::<Folders<H>>(host, &sealed.group, &targets).await?;
    Ok((plan, targets))
}

pub async fn lost<H: FilesHost>(host: &H, sealed: &SealedState) -> Result<bool, Error> {
    let people = targets(host, sealed, &[identity_contract::DeviceKind::Person]).await?;
    Ok(!mls_view::still_open(&sealed.group, &people))
}

pub async fn commit<H: WriteHost>(host: &H, held: &Held<H>, folder: &str) -> Result<(), Error> {
    let sealed = state(host, folder)
        .await?
        .ok_or_else(|| fault(format!("{folder} is not sealed")))?;
    let folder = sealed.folder.as_str();
    let at = place(&sealed);
    if !mls_view::follow(host, held, &at, &sealed.group).await? {
        return Err(fault(format!(
            "this device does not follow {folder}'s group yet"
        )));
    }
    let mut targets = targets(host, &sealed, kinds(&sealed.sealed.layout)).await?;
    mls_view::keep_seat(host, held, &at, &sealed.group, &mut targets).await?;
    let plan = plan::<Folders<H>>(host, &sealed.group, &targets).await?;
    if sealed.behind.is_none() && plan.is_empty() {
        return Ok(());
    }
    if !mine_live(host, held, &targets).await? {
        return Err(fault("this device holds no live files entry of a reader"));
    }
    let epoch = sealed.group.epoch;
    let op = {
        let keys = held.keys(host);
        let turn = keys.turn().await?;
        let proposed = proposed(&keys, &at, &plan).await;
        turn.end().await?;
        let (commit, welcome, left, opened) = proposed?;
        let (left, opened) = (crypt_secret(left)?, crypt_secret(opened)?);
        let chain = folder_of(held, folder)
            .chain(&opened, nonce()?, epoch, &left)
            .ok_or_else(|| fault("could not seal the chain"))?;
        held.local.borrow_mut().insert((at.clone(), epoch), left);
        Op::CommitFolder {
            path: folder.into(),
            commit,
            welcome,
            chain,
        }
    };
    let past = |next: &SealedState| place(next) == at && next.group.epoch > epoch;
    let result = landed(host, op, folder, past).await;
    let now = match &result {
        Ok(next) => next.clone(),
        Err(_) => state(host, folder)
            .await?
            .ok_or_else(|| fault(format!("{folder} is not sealed")))?,
    };
    mls_view::follow(host, held, &place(&now), &now.group).await?;
    result.map(|_| ())
}

async fn proposed(
    keys: &impl Keys,
    place: &str,
    plan: &Plan,
) -> Result<(Vec<u8>, Option<Vec<u8>>, Vec<u8>, Vec<u8>), Error> {
    let place = place.to_owned();
    let (adds, removes) = (plan.key_packages(), plan.removes.clone());
    let (commit, welcome) = keys.propose(place.clone(), adds, removes).await?;
    let label = crypt::FOLDER_KEY.to_owned();
    let left = keys.export(place.clone(), label.clone(), 32).await?;
    let opened = keys.export_pending(place, label, 32).await?;
    Ok((commit, welcome, left, opened))
}

pub async fn seal<H: WriteHost>(
    host: &H,
    held: &Held<H>,
    path: &str,
    policies: (u64, u64, u64),
    layout: Layout,
) -> Result<(), Error> {
    let (read, recover, audit) = policies;
    let op = Op::SealFolder {
        path: path.into(),
        read,
        recover,
        audit,
        layout,
    };
    let land = landed(host, op, path, |sealed| sealed.folder == path);
    sealed_by(host, held, path, land).await
}

pub async fn sealed_by<H: WriteHost, T>(
    host: &H,
    held: &Held<H>,
    path: &str,
    land: impl Future<Output = Result<T, Error>>,
) -> Result<(), Error> {
    let start = host.query(ask::FolderStart { path: path.into() }).await?;
    mls_view::seal(host, held, &place_at(path, start), land).await?;
    commit(host, held, path).await
}

async fn taken<H: FilesHost>(host: &H, path: &str) -> Result<bool, Error> {
    let asked = ask::Stat {
        path: path.into(),
        at: None,
    };
    let (_, entry) = host.query(asked).await?;
    Ok(entry.is_some())
}

pub async fn next_free<H: FilesHost>(host: &H, first: &str) -> Result<String, Error> {
    let mut path = first.to_owned();
    let mut number = 1u64;
    while taken(host, &path).await? {
        number += 1;
        path = format!("{first}-{number}");
    }
    Ok(path)
}

pub async fn beside<H: FilesHost>(host: &H, folder: &str) -> Result<String, Error> {
    let first = match folder.rsplit_once('-') {
        Some((first, number)) if number.parse::<u64>().is_ok() && taken(host, first).await? => {
            first
        }
        _ => folder,
    };
    next_free(host, first).await
}

pub async fn close<H: FilesHost>(host: &H, folder: &str, key: Vec<u8>) -> Result<(), Error> {
    let op = Op::CloseSealed {
        path: folder.into(),
        key,
    };
    host.submit_files(op).await.map(|_| ())
}

impl<H: FilesHost> Opened<'_, H> {
    fn meta(&self, id: &str, name: &str, dek: &Secret) -> Result<BTreeMap<String, String>, Error> {
        let crypt = self.crypt();
        let wrap = crypt
            .wrap(&self.key, nonce()?, self.epoch, id, dek)
            .ok_or_else(|| fault("could not wrap a file's key"))?;
        let sealed = self.seal_name(id, name)?;
        Ok(BTreeMap::from([
            (
                files_contract::sealed::EPOCH.to_owned(),
                self.epoch.to_string(),
            ),
            (files_contract::sealed::WRAP.to_owned(), wrap),
            (NAME.to_owned(), sealed),
        ]))
    }

    pub(crate) fn beside(&self, id: &str) -> Result<String, Error> {
        self.crypt()
            .dir_name_id(&self.names, id)
            .ok_or_else(|| fault("could not name an id"))
    }

    async fn dir_name(&self, host: &H, at: &str, id: &str, name: &str) -> Result<Change, Error> {
        let beside = self.beside(id)?;
        let dek = host.random32().await?;
        Ok(Change::Put {
            path: format!("{at}/{beside}"),
            exec: false,
            meta: self.meta(&beside, name, &dek)?,
            content: Content::Chunks {
                size: 0,
                chunks: Vec::new(),
            },
        })
    }

    pub async fn mkdir(
        &self,
        host: &H,
        below: &[String],
        name: &str,
    ) -> Result<Vec<Change>, Error> {
        seeded(host).await?;
        let at = self.path(below)?;
        let id = self.id(name)?;
        Ok(vec![
            Change::Mkdir {
                path: format!("{at}/{id}"),
            },
            self.dir_name(host, &at, &id, name).await?,
        ])
    }

    pub fn remove(&self, below: &[String], name: &str, dir: bool) -> Result<Vec<Change>, Error> {
        let at = self.path(below)?;
        let id = self.id(name)?;
        let mut changes = vec![Change::Remove {
            path: format!("{at}/{id}"),
        }];
        if dir {
            changes.push(Change::Remove {
                path: format!("{at}/{}", self.beside(&id)?),
            });
        }
        Ok(changes)
    }

    pub fn op(&self, base: Option<BlobId>, message: &str, changes: Vec<Change>) -> Op {
        Op::SealedCommit {
            folder: self.folder.clone(),
            epoch: self.epoch,
            base,
            message: message.into(),
            changes,
        }
    }
}

/// Puts a file on the network in segments sealed under `key`, which seals this file alone.
pub async fn put_sealed<H: WriteHost>(
    host: &H,
    key: &[u8; 32],
    plain: &impl Plain<H>,
) -> Result<Vec<BlobId>, Error> {
    let size = plain.size();
    let count = segments::count(size);
    let mut chunks = Vec::new();
    for index in 0..count {
        let length = segments::length(size, index);
        let read = plain.read(host, index * SEGMENT, length).await?;
        let sealed = segments::seal(key, index, index + 1 == count, &read)
            .map_err(|_| fault("could not seal a segment"))?;
        chunks.push(host.chunk(sealed).await?);
    }
    Ok(chunks)
}

impl<H: WriteHost> Opened<'_, H> {
    pub async fn put(
        &self,
        host: &H,
        below: &[String],
        name: &str,
        plain: &impl Plain<H>,
    ) -> Result<Change, Error> {
        seeded(host).await?;
        let id = self.id(name)?;
        let dek = host.random32().await?;
        let chunks = put_sealed(host, &dek, plain).await?;
        Ok(Change::Put {
            path: format!("{}/{id}", self.path(below)?),
            exec: false,
            meta: self.meta(&id, name, &dek)?,
            content: Content::Chunks {
                size: segments::sealed_size(plain.size()),
                chunks,
            },
        })
    }

    pub async fn moved(
        &self,
        host: &H,
        named: &Named,
        below: &[String],
        to: &str,
    ) -> Result<Vec<Change>, Error> {
        seeded(host).await?;
        let at = self.path(below)?;
        let id = self.id(to)?;
        match &named.entry.node {
            NodeRow::Dir { .. } => {
                let (from, was) = named
                    .entry
                    .path
                    .rsplit_once('/')
                    .ok_or_else(|| fault("a path without a folder"))?;
                Ok(vec![
                    Change::Move {
                        from: named.entry.path.clone(),
                        to: format!("{at}/{id}"),
                    },
                    Change::Remove {
                        path: format!("{from}/{}", self.beside(was)?),
                    },
                    self.dir_name(host, &at, &id, to).await?,
                ])
            }
            NodeRow::File { file, size, .. } => {
                let dek = self.dek(host, named).await?;
                let chunks = blobs_of(host, file).await?;
                Ok(vec![
                    Change::Remove {
                        path: named.entry.path.clone(),
                    },
                    Change::Put {
                        path: format!("{at}/{id}"),
                        exec: false,
                        meta: self.meta(&id, to, &dek)?,
                        content: Content::Chunks {
                            size: *size,
                            chunks,
                        },
                    },
                ])
            }
            NodeRow::Symlink { .. } => Err(fault("a sealed folder holds no symlinks")),
        }
    }
}

async fn blobs_of<H: FilesHost>(host: &H, file: &BlobId) -> Result<Vec<BlobId>, Error> {
    let asked = ask::Spans {
        file: *file,
        offset: 0,
        len: u64::MAX,
    };
    let held = host.query(asked).await?;
    let held = held.ok_or_else(|| fault("the network holds no such file"))?;
    Ok(held.spans.into_iter().map(|span| span.blob).collect())
}
