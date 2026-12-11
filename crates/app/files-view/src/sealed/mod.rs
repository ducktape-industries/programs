//! Sealed folders on this device (J-997): the read side is files-sealed's, over this view's host;
//! here, each folder sealed and committed, and the names and bytes written below it sealed only
//! here.
use std::collections::BTreeMap;
use std::ops::Deref;

use files::{BlobId, Change, Content, FileObj, Layout, Node, Op, SealedState};
use files_sealed::crypt::{SEGMENT, Secret};
use files_sealed::{FilesHost, Opened, PAGE, crypt_secret, fault, folder_of, nonce, readers};
use mls_view::mls_keys::{Ending, Keys};
use mls_view::{Plan, Target, mine_live, plan, targets_of};
use view::methods::{BlobBody, BlobGet, FileRead, HostRandom, NewBlob, PutBlobs, ReadFile};
use view::prelude::*;

pub(crate) use files_sealed::{NAME, Named, crypt, index, state};
pub(crate) use mls_view::{is_live, publish, ready};

pub(crate) type Folders = files_sealed::Folders<Host>;
pub(crate) type Held = files_sealed::Held<Host>;
pub(crate) type Slot = files_sealed::Slot<Host>;

fn kinds(layout: &Layout) -> &'static [identity::DeviceKind] {
    match layout {
        Layout::Company => &[identity::DeviceKind::Person, identity::DeviceKind::Node],
        Layout::Shared => &[identity::DeviceKind::Person],
    }
}

async fn random32(host: &Host) -> Result<Secret, Error> {
    let drawn = host.ask::<HostRandom>(32).await?;
    drawn
        .try_into()
        .map_err(|_| fault("host.random answered another length"))
}

pub(crate) async fn sweep(host: &Host) -> Result<(), Error> {
    let (swept, head) = host.query(files::ask::Swept).await?;
    if swept >= head {
        return Ok(());
    }
    loop {
        let more = host.submit_files(Op::Sweep { limit: PAGE }).await?;
        if !borsh::from_slice::<bool>(&more).unwrap_or(false) {
            return Ok(());
        }
    }
}

async fn landed(
    host: &Host,
    op: Op,
    folder: &str,
    done: impl Fn(&SealedState) -> bool,
) -> Result<SealedState, Error> {
    let shown = async || Ok::<_, Error>(state(host, folder).await?.filter(&done));
    match host.landed::<::files::Files, _>(op, shown).await? {
        Some(sealed) => Ok(sealed),
        None => Err(Error::new(
            "wrong_state",
            "the folder's change did not land",
        )),
    }
}

pub(crate) async fn waiting(
    host: &Host,
    sealed: &SealedState,
) -> Result<(Plan, BTreeMap<u64, Vec<Target>>), Error> {
    let accounts = readers(host, &sealed.folder).await?;
    let targets = targets_of::<Folders>(host, &accounts, kinds(&sealed.sealed.layout)).await?;
    let plan = plan::<Folders>(host, &sealed.group, &targets).await?;
    Ok((plan, targets))
}

pub(crate) async fn commit(host: &Host, held: &Held, folder: &str) -> Result<(), Error> {
    let sealed = state(host, folder)
        .await?
        .ok_or_else(|| fault(format!("{folder} is not sealed")))?;
    let folder = sealed.folder.as_str();
    if !mls_view::follow(host, held, folder, &sealed.group).await? {
        return Err(fault(format!(
            "this device does not follow {folder}'s group yet"
        )));
    }
    let (plan, targets) = waiting(host, &sealed).await?;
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
        let proposed = proposed(&keys, folder, &plan).await;
        turn.end().await?;
        let (commit, welcome, left, opened) = proposed?;
        let (left, opened) = (crypt_secret(left)?, crypt_secret(opened)?);
        let chain = folder_of(held, folder)
            .chain(&opened, nonce()?, epoch, &left)
            .ok_or_else(|| fault("could not seal the chain"))?;
        held.local
            .borrow_mut()
            .insert((folder.to_owned(), epoch), left);
        Op::CommitFolder {
            path: folder.into(),
            commit,
            welcome,
            chain,
        }
    };
    let result = landed(host, op, folder, |next| next.group.epoch > epoch).await;
    let now = match &result {
        Ok(next) => next.clone(),
        Err(_) => state(host, folder)
            .await?
            .ok_or_else(|| fault(format!("{folder} is not sealed")))?,
    };
    mls_view::follow(host, held, folder, &now.group).await?;
    result.map(|_| ())
}

async fn proposed(
    keys: &impl Keys,
    folder: &str,
    plan: &Plan,
) -> Result<(Vec<u8>, Option<Vec<u8>>, Vec<u8>, Vec<u8>), Error> {
    let place = folder.to_owned();
    let (adds, removes) = (plan.key_packages(), plan.removes.clone());
    let (commit, welcome) = keys.propose(place.clone(), adds, removes).await?;
    let label = crypt::FOLDER_KEY.to_owned();
    let left = keys.export(place.clone(), label.clone(), 32).await?;
    let opened = keys.export_pending(place, label, 32).await?;
    Ok((commit, welcome, left, opened))
}

pub(crate) async fn seal(
    host: &Host,
    held: &Held,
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
    mls_view::seal(host, held, path, land).await?;
    commit(host, held, path).await
}

pub(crate) struct Writing<'a>(Opened<'a, Host>);

impl<'a> Deref for Writing<'a> {
    type Target = Opened<'a, Host>;

    fn deref(&self) -> &Opened<'a, Host> {
        &self.0
    }
}

pub(crate) async fn opened<'a>(
    host: &Host,
    held: &'a Held,
    sealed: &SealedState,
) -> Result<Option<Writing<'a>>, Error> {
    Ok(files_sealed::opened(host, held, sealed).await?.map(Writing))
}

impl Writing<'_> {
    fn meta(&self, id: &str, name: &str, dek: &Secret) -> Result<BTreeMap<String, String>, Error> {
        let crypt = self.crypt();
        let wrap = crypt
            .wrap(&self.key, nonce()?, self.epoch, id, dek)
            .ok_or_else(|| fault("could not wrap a file's key"))?;
        let sealed = crypt
            .seal_name(&self.names, nonce()?, id, name)
            .ok_or_else(|| fault("could not seal a name"))?;
        Ok(BTreeMap::from([
            (files::sealed::EPOCH.to_owned(), self.epoch.to_string()),
            (files::sealed::WRAP.to_owned(), wrap),
            (NAME.to_owned(), sealed),
        ]))
    }

    pub(crate) async fn put(
        &self,
        host: &Host,
        below: &[String],
        name: &str,
        source: Source,
    ) -> Result<Change, Error> {
        let id = self.id(name)?;
        let dek = random32(host).await?;
        let size = source.size();
        let segments = crypt::segments(size);
        let mut chunks = Vec::new();
        for index in 0..segments {
            let offset = index * SEGMENT;
            let plain = source
                .read(host, offset, SEGMENT.min(size - offset))
                .await?;
            let last = index + 1 == segments;
            let sealed = crypt::seal_segment(&dek, index, last, &plain)
                .ok_or_else(|| fault("could not seal a segment"))?;
            let blob = NewBlob {
                kind: files::CHUNK.into(),
                body: BlobBody::Bytes(sealed),
            };
            let put = host.put(PutBlobs { blobs: vec![blob] }).await?;
            chunks.extend(put.into_iter().map(BlobId::Sha256));
        }
        Ok(Change::Put {
            path: format!("{}/{id}", self.path(below)?),
            exec: false,
            meta: self.meta(&id, name, &dek)?,
            content: Content::Chunks {
                size: crypt::sealed_size(size),
                chunks,
            },
        })
    }

    pub(crate) async fn mkdir(
        &self,
        host: &Host,
        below: &[String],
        name: &str,
    ) -> Result<Vec<Change>, Error> {
        let at = self.path(below)?;
        let id = self.id(name)?;
        Ok(vec![
            Change::Mkdir {
                path: format!("{at}/{id}"),
            },
            self.dir_name(host, &at, &id, name).await?,
        ])
    }

    async fn dir_name(&self, host: &Host, at: &str, id: &str, name: &str) -> Result<Change, Error> {
        let beside = self
            .crypt()
            .dir_name_id(&self.names, id)
            .ok_or_else(|| fault("could not name an id"))?;
        let dek = random32(host).await?;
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

    pub(crate) fn remove(
        &self,
        below: &[String],
        name: &str,
        dir: bool,
    ) -> Result<Vec<Change>, Error> {
        let at = self.path(below)?;
        let id = self.id(name)?;
        let mut changes = vec![Change::Remove {
            path: format!("{at}/{id}"),
        }];
        if dir {
            let beside = self
                .crypt()
                .dir_name_id(&self.names, &id)
                .ok_or_else(|| fault("could not name an id"))?;
            changes.push(Change::Remove {
                path: format!("{at}/{beside}"),
            });
        }
        Ok(changes)
    }

    pub(crate) async fn moved(
        &self,
        host: &Host,
        named: &Named,
        below: &[String],
        to: &str,
    ) -> Result<Vec<Change>, Error> {
        let at = self.path(below)?;
        let id = self.id(to)?;
        match &named.entry.node {
            Node::Dir { .. } => {
                let (from, beside) = named
                    .entry
                    .path
                    .rsplit_once('/')
                    .ok_or_else(|| fault("a path without a folder"))?;
                let beside = format!(
                    "{from}/{}",
                    self.crypt()
                        .dir_name_id(&self.names, beside)
                        .ok_or_else(|| fault("could not name an id"))?
                );
                Ok(vec![
                    Change::Move {
                        from: named.entry.path.clone(),
                        to: format!("{at}/{id}"),
                    },
                    Change::Remove { path: beside },
                    self.dir_name(host, &at, &id, to).await?,
                ])
            }
            Node::File { file, size, .. } => {
                let dek = self.dek(host, named).await?;
                let chunks = chunks_of(host, file).await?;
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
            Node::Symlink { .. } => Err(fault("a sealed folder holds no symlinks")),
        }
    }

    pub(crate) fn op(&self, base: Option<BlobId>, message: &str, changes: Vec<Change>) -> Op {
        Op::SealedCommit {
            folder: self.folder.clone(),
            epoch: self.epoch,
            base,
            message: message.into(),
            changes,
        }
    }
}

async fn chunks_of(host: &Host, file: &BlobId) -> Result<Vec<BlobId>, Error> {
    let body = host
        .ask::<BlobGet>(view::pictures::blob_get_id(file))
        .await?;
    let body = body.ok_or_else(|| fault("the network holds no such file"))?;
    let object: FileObj =
        borsh::from_slice(&body).map_err(|_| fault("a file object does not decode"))?;
    Ok(object.chunks)
}

pub(crate) enum Source {
    Picked { file: u64, size: u64 },
    Bytes(Vec<u8>),
}

impl Source {
    fn size(&self) -> u64 {
        match self {
            Source::Picked { size, .. } => *size,
            Source::Bytes(bytes) => bytes.len() as u64,
        }
    }

    async fn read(&self, host: &Host, offset: u64, len: u64) -> Result<Vec<u8>, Error> {
        match self {
            Source::Picked { file, .. } => {
                let asked = ReadFile {
                    file: *file,
                    offset,
                    len,
                };
                host.ask::<FileRead>(asked).await
            }
            Source::Bytes(bytes) => Ok(bytes[offset as usize..(offset + len) as usize].to_vec()),
        }
    }
}
