//! Sealed folders on this device (J-997): its own MLS member under a `files` entry in identity
//! (mls-view), each folder's group followed commit by commit, its epochs' keys walked back through
//! the chain (`crypt`), and the names and bytes below a folder sealed and opened only here.
pub(crate) mod crypt;
pub(crate) mod index;

use std::cell::RefCell;
use std::collections::BTreeMap;

use files::{BlobId, Change, Content, EntryInfo, FileObj, Layout, Node, Op, SealedState, ask};
use mls_member::Refused;
use mls_view::{Program, mine_live, plan, targets_of};
use view::methods::{
    BlobBody, BlobGet, FileRead, HostRandom, NewBlob, PutBlobs, ReadFile, Submit, Submitted,
};
use view::prelude::*;

pub(crate) use mls_view::{is_live, publish, ready};

use crypt::{Folder, NONCE, SEGMENT, Secret};

const PAGE: u32 = 200;
pub(crate) const NAME: &str = "sealed-name";

pub(crate) struct Folders;

impl Program for Folders {
    const PROGRAM: &'static str = files::PROGRAM;
    const DEVICE_SECRET: &'static str = "files-seal/device";
    const STATE_KEY: &'static str = "files-mls/key";
    const STATE: &'static str = "files-mls/state";
    type Local = RefCell<BTreeMap<(String, u64), Secret>>;

    fn group_id(chain: &[u8], place: &str) -> Vec<u8> {
        files::group_id(chain, place)
    }

    async fn group(host: &Host, place: &str) -> Result<Option<mls_groups::Group>, Error> {
        let sealed = state(host, place).await?;
        Ok(sealed
            .filter(|sealed| sealed.folder == place)
            .map(|sealed| sealed.group))
    }

    async fn welcome(host: &Host, place: &str, epoch: u64) -> Result<Option<Vec<u8>>, Error> {
        let asked = ask::FolderWelcome {
            path: place.into(),
            epoch,
        };
        host.query(asked).await
    }

    async fn commits(
        host: &Host,
        place: &str,
        from: u64,
        limit: u32,
    ) -> Result<Vec<(u64, Vec<u8>)>, Error> {
        let asked = ask::FolderCommits {
            path: place.into(),
            from,
            limit,
        };
        host.query(asked).await
    }

    async fn key_packages(host: &Host, devices: Vec<Vec<u8>>) -> Result<Vec<Vec<u8>>, Error> {
        let offered = host.query(ask::KeyPackages { devices }).await?;
        Ok(offered
            .into_iter()
            .filter_map(|(_, package)| package)
            .collect())
    }

    async fn rejoin(host: &Host, place: &str) -> Result<(), Error> {
        let op = Op::Rejoin { path: place.into() };
        submit(host, op).await.map(|_| ())
    }

    async fn publish_key_packages(
        host: &Host,
        key_packages: Vec<Vec<u8>>,
        last_resort: Vec<u8>,
    ) -> Result<(), Error> {
        let op = Op::PublishKeyPackages {
            key_packages,
            last_resort: Some(last_resort),
        };
        submit(host, op).await.map(|_| ())
    }
}

pub(crate) type Held = mls_view::Held<Folders>;
pub(crate) type Slot = mls_view::Slot<Folders>;

fn fault(what: impl std::fmt::Display) -> Error {
    Error::new("wrong_state", format!("sealed folder: {what}"))
}

fn refused(refusal: Refused) -> Error {
    fault(refusal.0)
}

async fn random32(host: &Host) -> Result<Secret, Error> {
    let drawn = host.ask::<HostRandom>(32).await?;
    drawn
        .try_into()
        .map_err(|_| fault("host.random answered another length"))
}

fn nonce() -> Result<[u8; NONCE], Error> {
    mls_member::random::bytes::<NONCE>().ok_or_else(|| fault("no randomness seeded"))
}

async fn submit(host: &Host, op: Op) -> Result<Vec<u8>, Error> {
    match host.ask::<Submit<::files::Files>>(op).await? {
        Submitted::Applied { output, .. } => Ok(output),
        Submitted::Refused { refusal, .. } => Err(refusal),
        Submitted::InDoubt { .. } => Err(Error::new("in_doubt", "no answer came back")),
    }
}

pub(crate) async fn state(host: &Host, path: &str) -> Result<Option<SealedState>, Error> {
    host.query(ask::Sealed { path: path.into() }).await
}

async fn readers(host: &Host, folder: &str) -> Result<Vec<u64>, Error> {
    let mut readers = Vec::new();
    loop {
        let asked = ask::Readers {
            path: folder.into(),
            after: readers.last().copied(),
            limit: PAGE,
        };
        let page = host.query(asked).await?;
        let more = page.len() >= PAGE as usize;
        readers.extend(page);
        if !more {
            return Ok(readers);
        }
    }
}

pub(crate) async fn sweep(host: &Host) -> Result<(), Error> {
    let (swept, head) = host.query(ask::Swept).await?;
    if swept >= head {
        return Ok(());
    }
    loop {
        let more = submit(host, Op::Sweep { limit: PAGE }).await?;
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
    let accounts = readers(host, folder).await?;
    let targets = targets_of::<Folders>(host, &accounts).await?;
    let plan = plan::<Folders>(host, &sealed.group, &targets).await?;
    if sealed.behind.is_none() && plan.is_empty() {
        return Ok(());
    }
    if !mine_live(held, &targets) {
        return Err(fault("this device holds no live files entry of a reader"));
    }
    let epoch = sealed.group.epoch;
    let op = {
        let turn = held.turn(folder);
        let _turn = turn.lock().await;
        let mut member = held.member.borrow_mut();
        let (commit, welcome) = member
            .propose(folder, &plan.adds, &plan.removes)
            .map_err(refused)?;
        let left = member
            .export(folder, crypt::FOLDER_KEY, 32)
            .map_err(refused)?;
        let opened = member
            .export_pending(folder, crypt::FOLDER_KEY, 32)
            .map_err(refused)?;
        drop(member);
        held.keep(host)?;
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

fn crypt_secret(bytes: Vec<u8>) -> Result<Secret, Error> {
    bytes
        .try_into()
        .map_err(|_| fault("the exporter answered another length"))
}

fn folder_of<'a>(held: &'a Held, folder: &'a str) -> Folder<'a> {
    Folder {
        network: &held.chain,
        path: folder,
    }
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

pub(crate) async fn folder_key(
    host: &Host,
    held: &Held,
    folder: &str,
    epoch: u64,
) -> Result<Secret, Error> {
    if let Some(key) = held.local.borrow().get(&(folder.to_owned(), epoch)) {
        return Ok(*key);
    }
    let now = held
        .member
        .borrow()
        .epoch(folder)
        .ok_or_else(|| fault(format!("this device holds no group for {folder}")))?;
    if epoch > now {
        return Err(fault(format!(
            "{folder} is at epoch {now} on this device, not yet {epoch}"
        )));
    }
    let mut key = crypt_secret(
        held.member
            .borrow()
            .export(folder, crypt::FOLDER_KEY, 32)
            .map_err(refused)?,
    )?;
    held.local
        .borrow_mut()
        .insert((folder.to_owned(), now), key);
    let mut links = BTreeMap::new();
    let mut from = epoch + 1;
    while from <= now {
        let asked = ask::Chain {
            path: folder.into(),
            from,
            limit: PAGE,
        };
        let page = host.query(asked).await?;
        let Some(&(last, _)) = page.last() else {
            break;
        };
        links.extend(page);
        from = last + 1;
    }
    for at in (epoch..now).rev() {
        let link = links
            .get(&(at + 1))
            .ok_or_else(|| fault(format!("{folder} holds no chain link at epoch {}", at + 1)))?;
        key = folder_of(held, folder)
            .unchain(&key, at, link)
            .ok_or_else(|| {
                fault(format!(
                    "{folder}'s chain link at epoch {} does not open",
                    at + 1
                ))
            })?;
        held.local.borrow_mut().insert((folder.to_owned(), at), key);
    }
    Ok(key)
}

pub(crate) struct Named {
    pub(crate) name: String,
    pub(crate) id: String,
    pub(crate) entry: EntryInfo,
}

pub(crate) struct Writing<'a> {
    held: &'a Held,
    pub(crate) folder: String,
    pub(crate) epoch: u64,
    key: Secret,
    names: Secret,
}

pub(crate) async fn opened<'a>(
    host: &Host,
    held: &'a Held,
    sealed: &SealedState,
) -> Result<Option<Writing<'a>>, Error> {
    let folder = sealed.folder.clone();
    if !mls_view::follow(host, held, &folder, &sealed.group).await? {
        return Ok(None);
    }
    let epoch = sealed.group.epoch;
    let key = folder_key(host, held, &folder, epoch).await?;
    let first = folder_key(host, held, &folder, 0).await?;
    let names = folder_of(held, &folder)
        .name_key(&first)
        .ok_or_else(|| fault("could not derive the name key"))?;
    Ok(Some(Writing {
        held,
        folder,
        epoch,
        key,
        names,
    }))
}

impl Writing<'_> {
    fn crypt(&self) -> Folder<'_> {
        folder_of(self.held, &self.folder)
    }

    fn id(&self, name: &str) -> Result<String, Error> {
        self.crypt()
            .name_id(&self.names, name)
            .ok_or_else(|| fault("could not name an id"))
    }

    pub(crate) fn path(&self, below: &[String]) -> Result<String, Error> {
        let mut path = self.folder.clone();
        for name in below {
            path.push('/');
            path.push_str(&self.id(name)?);
        }
        Ok(path)
    }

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

    async fn dek(&self, host: &Host, named: &Named) -> Result<Secret, Error> {
        let epoch = epoch_of(&named.entry)
            .ok_or_else(|| fault(format!("{} names no epoch", named.entry.path)))?;
        let wrap = named
            .entry
            .meta
            .get(files::sealed::WRAP)
            .ok_or_else(|| fault(format!("{} carries no wrap", named.entry.path)))?;
        let key = folder_key(host, self.held, &self.folder, epoch).await?;
        self.crypt()
            .unwrap(&key, epoch, &named.id, wrap)
            .ok_or_else(|| fault(format!("{}'s key does not open", named.entry.path)))
    }

    pub(crate) async fn list(
        &self,
        host: &Host,
        below: &[String],
    ) -> Result<(Option<BlobId>, Vec<Named>), Error> {
        let path = self.path(below)?;
        let mut snapshot = None;
        let mut entries = Vec::new();
        let mut page = files::PageRequest::first(u64::from(PAGE));
        loop {
            let asked = ask::List {
                path: path.clone(),
                at: snapshot,
                page: page.clone(),
            };
            let (at, listed) = host.query(asked).await?;
            snapshot = at;
            entries.extend(listed.items);
            match listed.next {
                Some(next) => page = files::PageRequest::resume(Some(next), u64::from(PAGE)),
                None => break,
            }
        }
        let crypt = self.crypt();
        let id_of =
            |entry: &EntryInfo| entry.path.rsplit('/').next().unwrap_or_default().to_owned();
        let named = |entry: &EntryInfo, id: &str| {
            let sealed = entry.meta.get(NAME)?;
            crypt.open_name(&self.names, id, sealed)
        };
        let beside: BTreeMap<String, &EntryInfo> =
            entries.iter().map(|entry| (id_of(entry), entry)).collect();
        let mut shown = Vec::new();
        for entry in &entries {
            let id = id_of(entry);
            let name = match &entry.node {
                Node::Dir { .. } => {
                    let sibling = crypt.dir_name_id(&self.names, &id);
                    let sibling = sibling
                        .and_then(|sibling| beside.get(&sibling).map(|entry| (sibling, *entry)));
                    sibling.and_then(|(sibling, entry)| named(entry, &sibling))
                }
                _ => named(entry, &id).filter(|name| {
                    crypt.name_id(&self.names, name).as_deref() == Some(id.as_str())
                }),
            };
            if let Some(name) = name {
                shown.push(Named {
                    name,
                    id,
                    entry: entry.clone(),
                });
            }
        }
        shown.sort_by(|a, b| a.name.cmp(&b.name));
        Ok((snapshot, shown))
    }

    pub(crate) async fn read(
        &self,
        host: &Host,
        at: Option<BlobId>,
        named: &Named,
        limit: u64,
    ) -> Result<(Vec<u8>, bool), Error> {
        let Node::File { size, .. } = &named.entry.node else {
            return Err(fault(format!("{} is not a file", named.name)));
        };
        let dek = self.dek(host, named).await?;
        let chunks = size.div_ceil(files::CHUNK_SIZE);
        let wanted = chunks.min(limit.div_ceil(SEGMENT));
        let mut plain = Vec::new();
        for index in 0..wanted {
            let asked = ask::Read {
                path: named.entry.path.clone(),
                at,
                offset: index * files::CHUNK_SIZE,
                len: files::CHUNK_SIZE,
            };
            let read = host.query(asked).await?;
            let opened = crypt::open_segment(&dek, index, index + 1 == chunks, &read.bytes)
                .ok_or_else(|| fault(format!("{} does not open at chunk {index}", named.name)))?;
            plain.extend(opened);
        }
        let whole = wanted == chunks && plain.len() as u64 <= limit;
        plain.truncate(limit as usize);
        Ok((plain, whole))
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

fn epoch_of(entry: &EntryInfo) -> Option<u64> {
    entry.meta.get(files::sealed::EPOCH)?.parse().ok()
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
