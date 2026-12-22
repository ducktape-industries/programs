//! A sealed folder read on any device: its group followed by mls-view, its epochs' keys
//! walked back through the chain files keeps, its names and bytes opened and its search index, the
//! same on a person's device (files-view) and on the company's node (halo-extension-files).
pub mod asking;
pub mod contents;
pub mod crypt;
pub mod delivery;
#[cfg(feature = "view")]
mod in_view;
pub mod index;
#[cfg(any(feature = "personal", test))]
pub mod personal;
pub mod settings;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::marker::PhantomData;

use error::Error;
use files_contract::{BlobId, EntryInfo, Node, Op, SealedState, ask};
use mls_view::mls_keys::{self, KeptAt, Keys, Names};
use mls_view::{Device, Group, Program};

use crypt::Folder;
pub use crypt::{NONCE, SEGMENT, Secret};
#[cfg(feature = "view")]
pub use in_view::{keep_sealed, kept_sealed};

pub const PAGE: u32 = 200;
pub const NAME: &str = "sealed-name";

pub trait FilesHost: Device + 'static {
    fn submit_files(&self, op: Op) -> impl Future<Output = Result<Vec<u8>, Error>>;
}

pub struct Folders<H>(PhantomData<H>);

const NAMES: Names = Names {
    device_secret: "files-seal/device",
    state_key: "files-mls/key",
    state: "files-mls/state",
};

impl<H: FilesHost> Program for Folders<H> {
    const PROGRAM: &'static str = files_contract::PROGRAM;
    type Local = RefCell<BTreeMap<(String, u64), Secret>>;
    type Host = H;
    type Kept = mls_keys::Kept;
    type Keys<'a>
        = KeptAt<'a, H>
    where
        Self: 'a;

    fn group_id(chain: &[u8], place: &str) -> Vec<u8> {
        files_contract::group_id(chain, place)
    }

    async fn open(host: &H, chain: Vec<u8>, account: u64) -> Result<mls_keys::Kept, Error> {
        mls_keys::Kept::open(host, NAMES, chain, account, Self::group_id).await
    }

    fn keys<'a>(host: &'a H, kept: &'a mls_keys::Kept) -> KeptAt<'a, H> {
        kept.at(host)
    }

    async fn group(host: &H, place: &str) -> Result<Option<mls_groups::Group>, Error> {
        let sealed = state(host, place).await?;
        Ok(sealed
            .filter(|sealed| sealed.folder == place)
            .map(|sealed| sealed.group))
    }

    async fn welcome(host: &H, place: &str, epoch: u64) -> Result<Option<Vec<u8>>, Error> {
        let asked = ask::FolderWelcome {
            path: place.into(),
            epoch,
        };
        host.query(asked).await
    }

    async fn commits(
        host: &H,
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

    async fn key_packages(host: &H, devices: Vec<Vec<u8>>) -> Result<Vec<mls_view::Add>, Error> {
        let offered = host.query(ask::KeyPackages { devices }).await?;
        Ok(offered
            .into_iter()
            .filter_map(|(device, package)| {
                let key_package = package?;
                Some(mls_view::Add {
                    device,
                    key_package,
                })
            })
            .collect())
    }

    async fn recover(
        host: &H,
        held: &mls_view::Held<Self>,
        place: &str,
        _group: &Group,
    ) -> Result<bool, Error> {
        if held.keys(host).epoch(place.to_owned()).await?.is_some() {
            return Ok(false);
        }
        let op = Op::Rejoin { path: place.into() };
        host.submit_files(op).await.map(|_| false)
    }

    async fn publish_key_packages(
        host: &H,
        key_packages: Vec<Vec<u8>>,
        last_resort: Vec<u8>,
    ) -> Result<(), Error> {
        let op = Op::PublishKeyPackages {
            key_packages,
            last_resort: Some(last_resort),
        };
        host.submit_files(op).await.map(|_| ())
    }
}

pub type Held<H> = mls_view::Held<Folders<H>>;
pub type Slot<H> = mls_view::Slot<Folders<H>>;

pub fn fault(what: impl std::fmt::Display) -> Error {
    Error::new("wrong_state", format!("sealed folder: {what}"))
}

pub fn nonce() -> Result<[u8; NONCE], Error> {
    mls_member::random::bytes::<NONCE>().ok_or_else(|| fault("no randomness seeded"))
}

pub async fn state<H: FilesHost>(host: &H, path: &str) -> Result<Option<SealedState>, Error> {
    host.query(ask::Sealed { path: path.into() }).await
}

pub fn inside(folder: &str, path: &str) -> bool {
    let root = folder.trim_end_matches('/');
    path.strip_prefix(root)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

pub async fn over<H: FilesHost>(
    host: &H,
    path: &str,
    clear: &str,
) -> Result<Option<SealedState>, Error> {
    let known = inside(clear, path).then_some(clear.len());
    let ends = path.match_indices('/').map(|(at, _)| at).skip(1);
    for end in ends.chain([path.len()]) {
        let is_known_open = known.is_some_and(|known| end < known);
        if is_known_open {
            continue;
        }
        if let Some(sealed) = state(host, &path[..end]).await? {
            return Ok(Some(sealed));
        }
    }
    Ok(None)
}

pub async fn readers<H: FilesHost>(host: &H, folder: &str) -> Result<Vec<u64>, Error> {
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

pub fn crypt_secret(bytes: Vec<u8>) -> Result<Secret, Error> {
    bytes
        .try_into()
        .map_err(|_| fault("the exporter answered another length"))
}

pub fn folder_of<'a, H: FilesHost>(held: &'a Held<H>, folder: &'a str) -> Folder<'a> {
    Folder {
        network: &held.chain,
        path: folder,
    }
}

pub async fn folder_key<H: FilesHost>(
    host: &H,
    held: &Held<H>,
    folder: &str,
    epoch: u64,
) -> Result<Secret, Error> {
    if let Some(key) = held.local.borrow().get(&(folder.to_owned(), epoch)) {
        return Ok(*key);
    }
    let keys = held.keys(host);
    let now = (keys.epoch(folder.to_owned()).await?)
        .ok_or_else(|| fault(format!("this device holds no group for {folder}")))?;
    if epoch > now {
        return Err(fault(format!(
            "{folder} is at epoch {now} on this device, not yet {epoch}"
        )));
    }
    let label = crypt::FOLDER_KEY.to_owned();
    let mut key = crypt_secret(keys.export(folder.to_owned(), label, 32).await?)?;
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

pub struct Named {
    pub name: String,
    pub id: String,
    pub entry: EntryInfo,
}

enum Source<'a, H: FilesHost> {
    Group(&'a Held<H>),
    Personal(&'a contents::History),
}

pub struct Opened<'a, H: FilesHost> {
    source: Source<'a, H>,
    pub folder: String,
    pub epoch: u64,
    pub key: Secret,
    pub names: Secret,
}

pub async fn opened<'a, H: FilesHost>(
    host: &H,
    held: &'a Held<H>,
    sealed: &SealedState,
) -> Result<Option<Opened<'a, H>>, Error> {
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
    Ok(Some(Opened {
        source: Source::Group(held),
        folder,
        epoch,
        key,
        names,
    }))
}

impl<H: FilesHost> Opened<'_, H> {
    pub fn crypt(&self) -> Folder<'_> {
        match self.source {
            Source::Group(held) => folder_of(held, &self.folder),
            Source::Personal(history) => Folder {
                network: &history.network,
                path: &self.folder,
            },
        }
    }

    fn names_at(&self, epoch: u64) -> Option<Secret> {
        match self.source {
            Source::Group(_) => Some(self.names),
            Source::Personal(history) => self.crypt().name_key(history.keys.get(&epoch)?),
        }
    }

    pub fn seal_name(&self, id: &str, name: &str) -> Result<String, Error> {
        let key = self
            .names_at(self.epoch)
            .ok_or_else(|| fault("no name key at this epoch"))?;
        self.crypt()
            .seal_name(&key, nonce()?, id, name)
            .ok_or_else(|| fault("could not seal a name"))
    }

    pub fn id(&self, name: &str) -> Result<String, Error> {
        self.crypt()
            .name_id(&self.names, name)
            .ok_or_else(|| fault("could not name an id"))
    }

    pub fn path(&self, below: &[String]) -> Result<String, Error> {
        let mut path = self.folder.clone();
        for name in below {
            path.push('/');
            path.push_str(&self.id(name)?);
        }
        Ok(path)
    }

    pub async fn dek(&self, host: &H, named: &Named) -> Result<Secret, Error> {
        let epoch = epoch_of(&named.entry)
            .ok_or_else(|| fault(format!("{} names no epoch", named.entry.path)))?;
        let wrap = named
            .entry
            .meta
            .get(files_contract::sealed::WRAP)
            .ok_or_else(|| fault(format!("{} carries no wrap", named.entry.path)))?;
        let key = match self.source {
            Source::Group(held) => folder_key(host, held, &self.folder, epoch).await?,
            Source::Personal(history) => *history
                .keys
                .get(&epoch)
                .ok_or_else(|| fault("no files key at this epoch"))?,
        };
        self.crypt()
            .unwrap(&key, epoch, &named.id, wrap)
            .ok_or_else(|| fault(format!("{}'s key does not open", named.entry.path)))
    }

    pub async fn list(
        &self,
        host: &H,
        below: &[String],
    ) -> Result<(Option<BlobId>, Vec<Named>), Error> {
        let path = self.path(below)?;
        let mut snapshot = None;
        let mut entries = Vec::new();
        let mut page = files_contract::PageRequest::first(u64::from(PAGE));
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
                Some(next) => {
                    page = files_contract::PageRequest::resume(Some(next), u64::from(PAGE))
                }
                None => break,
            }
        }
        let crypt = self.crypt();
        let id_of =
            |entry: &EntryInfo| entry.path.rsplit('/').next().unwrap_or_default().to_owned();
        let named = |entry: &EntryInfo, id: &str| {
            let sealed = entry.meta.get(NAME)?;
            let names = self.names_at(epoch_of(entry)?)?;
            crypt.open_name(&names, id, sealed)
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

    pub async fn read(
        &self,
        host: &H,
        at: Option<BlobId>,
        named: &Named,
        limit: u64,
    ) -> Result<(Vec<u8>, bool), Error> {
        let Node::File { size, .. } = &named.entry.node else {
            return Err(fault(format!("{} is not a file", named.name)));
        };
        let dek = self.dek(host, named).await?;
        let chunks = size.div_ceil(files_contract::CHUNK_SIZE);
        let wanted = chunks.min(limit.div_ceil(SEGMENT));
        let mut plain = Vec::new();
        for index in 0..wanted {
            let asked = ask::Read {
                path: named.entry.path.clone(),
                at,
                offset: index * files_contract::CHUNK_SIZE,
                len: files_contract::CHUNK_SIZE,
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
}

pub fn epoch_of(entry: &EntryInfo) -> Option<u64> {
    entry.meta.get(files_contract::sealed::EPOCH)?.parse().ok()
}
