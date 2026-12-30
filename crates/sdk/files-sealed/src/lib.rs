//! A sealed folder read on any device: its group followed by mls-view, its epochs' keys
//! walked back through the chain files keeps, its names and bytes opened and its search index, the
//! same on a person's device (files-view) and on the company's node (halo-extension-files); what
//! is written below one, and each change of its readers, is built here too (`writing`).
pub mod asking;
pub mod contents;
pub mod crypt;
pub mod delivery;
#[cfg(feature = "view")]
mod in_view;
pub mod index;
#[cfg(any(feature = "personal", test))]
pub mod personal;
#[cfg(feature = "personal")]
mod protection;
pub mod settings;
#[cfg(all(test, feature = "view", feature = "personal"))]
mod tests;
mod writing;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::marker::PhantomData;

#[cfg(feature = "personal")]
use borsh::{BorshDeserialize, BorshSerialize};
use error::Error;
use files_contract::{EntryRow, NodeRow, Op, SealedState, SealedTo, ask};
use mls_groups::{generation_of, place_at, placed};
use mls_view::mls_keys::{self, KeptAt, Keys, Names};
use mls_view::{Device, Group, Program};

use crypt::Folder;
pub use crypt::{NONCE, Secret};
#[cfg(feature = "view")]
pub use in_view::{Source, keep_sealed, kept_sealed};
#[cfg(feature = "personal")]
pub use protection::{Below, Personal, Protection, Reader, Ready, Stands, Unwritten, up_to_date};
pub use seal::segments::{self, SEGMENT};
pub use writing::{
    Plain, WriteHost, beside, close, commit, lost, next_free, node_of, put_sealed, seal, sealed_by,
    waiting,
};

const _: () = assert!(segments::SEALED == files_contract::CHUNK_SIZE);

pub const PAGE: u32 = 200;
pub const NAME: &str = "sealed-name";
/// What a commit below a seal says where its writer says nothing: its message is public.
pub const SEALED_MESSAGE: &str = "A sealed change";

pub trait FilesHost: Device + 'static {
    fn submit_files(&self, op: Op) -> impl Future<Output = Result<Vec<u8>, Error>>;
}

/// A device that keeps what opens its folders by name, closed to everyone but itself.
pub trait SecretHost: FilesHost {
    fn secret_at(&self, name: &str) -> impl Future<Output = Result<Option<Vec<u8>>, Error>>;
    fn keep_secret(
        &self,
        name: &str,
        value: Option<Vec<u8>>,
    ) -> impl Future<Output = Result<(), Error>>;
}

#[cfg(feature = "personal")]
pub(crate) async fn secret<H: SecretHost, T: BorshDeserialize>(
    host: &H,
    name: &str,
) -> Result<Option<T>, Error> {
    let kept = host.secret_at(name).await?;
    let read = kept.map(|bytes| borsh::from_slice(&bytes).map_err(fault));
    read.transpose()
}

#[cfg(feature = "personal")]
pub(crate) async fn set_secret<H: SecretHost, T: BorshSerialize>(
    host: &H,
    name: &str,
    value: Option<&T>,
) -> Result<(), Error> {
    let bytes = value.map(borsh::to_vec).transpose().map_err(fault)?;
    host.keep_secret(name, bytes).await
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
        let (folder, start) = placed(place);
        let sealed = state(host, folder).await?;
        Ok(sealed
            .filter(|sealed| sealed.folder == folder)
            .map(|sealed| sealed.group)
            .filter(|group| generation_of(&group.group_id) == start))
    }

    async fn welcome(host: &H, place: &str, epoch: u64) -> Result<Option<Vec<u8>>, Error> {
        let asked = ask::FolderWelcome {
            path: placed(place).0.into(),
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
            path: placed(place).0.into(),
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
        let op = Op::Rejoin {
            path: placed(place).0.into(),
        };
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

/// The names under `folder` that lead to `path`; none for the folder itself.
pub fn below(folder: &str, path: &str) -> Option<Vec<String>> {
    let rest = path.strip_prefix(folder.trim_end_matches('/'))?;
    let names = rest.split('/').filter(|name| !name.is_empty());
    inside(folder, path).then(|| names.map(str::to_owned).collect())
}

/// Where under `folder` a path lies, and its last name; None for the folder itself.
pub fn split(folder: &str, path: &str) -> Option<(Vec<String>, String)> {
    let mut below = below(folder, path)?;
    let name = below.pop()?;
    Some((below, name))
}

/// The sealed folder a path lies in, and who opens it.
pub enum Over {
    Group(Box<SealedState>),
    Account { folder: String, account: u64 },
}

async fn sealed_at<H: FilesHost>(host: &H, folder: &str) -> Result<Option<Over>, Error> {
    let folder = folder.to_owned();
    let paths = vec![folder.clone()];
    let sealed = host.query(ask::SealedTo { paths }).await?;
    let Some(sealed) = sealed.into_iter().next().flatten() else {
        return Ok(None);
    };
    match sealed.read() {
        Some(SealedTo::Account(account)) => Ok(Some(Over::Account { folder, account })),
        Some(SealedTo::Group) => {
            let state = state(host, &folder).await?;
            Ok(state.map(|state| Over::Group(Box::new(state))))
        }
        None => Err(fault("sealed in a way this build cannot read")),
    }
}

pub async fn over<H: FilesHost>(host: &H, path: &str, clear: &str) -> Result<Option<Over>, Error> {
    let known = inside(clear, path).then_some(clear.len());
    let ends = path.match_indices('/').map(|(at, _)| at).skip(1);
    for end in ends.chain([path.len()]) {
        let is_known_open = known.is_some_and(|known| end < known);
        if is_known_open {
            continue;
        }
        if let Some(sealed) = sealed_at(host, &path[..end]).await? {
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

pub fn place(sealed: &SealedState) -> String {
    place_at(&sealed.folder, generation_of(&sealed.group.group_id))
}

pub async fn folder_key<H: FilesHost>(
    host: &H,
    held: &Held<H>,
    place: &str,
    epoch: u64,
) -> Result<Secret, Error> {
    if let Some(key) = held.local.borrow().get(&(place.to_owned(), epoch)) {
        return Ok(*key);
    }
    let (folder, _) = placed(place);
    let keys = held.keys(host);
    let now = (keys.epoch(place.to_owned()).await?)
        .ok_or_else(|| fault(format!("this device holds no group for {folder}")))?;
    if epoch > now {
        return Err(fault(format!(
            "{folder} is at epoch {now} on this device, not yet {epoch}"
        )));
    }
    let label = crypt::FOLDER_KEY.to_owned();
    let mut key = crypt_secret(keys.export(place.to_owned(), label, 32).await?)?;
    held.local.borrow_mut().insert((place.to_owned(), now), key);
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
        held.local.borrow_mut().insert((place.to_owned(), at), key);
    }
    Ok(key)
}

pub struct Named {
    pub name: String,
    pub id: String,
    pub entry: EntryRow,
}

enum Keyed<'a, H: FilesHost> {
    Group(&'a Held<H>, String),
    Personal(&'a contents::History),
}

pub struct Opened<'a, H: FilesHost> {
    keyed: Keyed<'a, H>,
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
    let place = place(sealed);
    if !mls_view::follow(host, held, &place, &sealed.group).await? {
        return Ok(None);
    }
    let epoch = sealed.group.epoch;
    let key = folder_key(host, held, &place, epoch).await?;
    let first = folder_key(host, held, &place, 0).await?;
    let names = folder_of(held, &folder)
        .name_key(&first)
        .ok_or_else(|| fault("could not derive the name key"))?;
    Ok(Some(Opened {
        keyed: Keyed::Group(held, place),
        folder,
        epoch,
        key,
        names,
    }))
}

impl<H: FilesHost> Opened<'_, H> {
    pub fn crypt(&self) -> Folder<'_> {
        match self.keyed {
            Keyed::Group(held, _) => folder_of(held, &self.folder),
            Keyed::Personal(history) => Folder {
                network: &history.network,
                path: &self.folder,
            },
        }
    }

    fn names_at(&self, epoch: u64) -> Option<Secret> {
        match self.keyed {
            Keyed::Group(..) => Some(self.names),
            Keyed::Personal(history) => self.crypt().name_key(history.keys.get(&epoch)?),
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
        let epoch = epoch_of(&named.entry.meta)
            .ok_or_else(|| fault(format!("{} names no epoch", named.entry.path)))?;
        let wrap = named
            .entry
            .meta
            .get(files_contract::sealed::WRAP)
            .ok_or_else(|| fault(format!("{} carries no wrap", named.entry.path)))?;
        let key = match &self.keyed {
            Keyed::Group(held, place) => folder_key(host, held, place, epoch).await?,
            Keyed::Personal(history) => *history
                .keys
                .get(&epoch)
                .ok_or_else(|| fault("no files key at this epoch"))?,
        };
        self.crypt()
            .unwrap(&key, epoch, &named.id, wrap)
            .ok_or_else(|| fault(format!("{}'s key does not open", named.entry.path)))
    }

    fn name_of<'e>(
        &self,
        entry: &'e EntryRow,
        id: &str,
        beside: impl FnOnce(&str) -> Option<&'e EntryRow>,
    ) -> Option<String> {
        let crypt = self.crypt();
        let opened = |entry: &EntryRow, id: &str| {
            let sealed = entry.meta.get(NAME)?;
            let names = self.names_at(epoch_of(&entry.meta)?)?;
            crypt.open_name(&names, id, sealed)
        };
        match &entry.node {
            NodeRow::Dir { .. } => {
                let holds_its_name = crypt.dir_name_id(&self.names, id)?;
                opened(beside(&holds_its_name)?, &holds_its_name)
            }
            _ => opened(entry, id)
                .filter(|name| crypt.name_id(&self.names, name).as_deref() == Some(id)),
        }
    }

    /// What stands under each clear name in the folder it is asked in, by the paths the names are
    /// kept at: a folder's other entries are not read.
    pub async fn find(
        &self,
        host: &H,
        asked: &[(Vec<String>, String)],
    ) -> Result<Vec<Option<Named>>, Error> {
        let mut ids = Vec::new();
        let mut paths = Vec::new();
        for (below, name) in asked {
            let (at, id) = (self.path(below)?, self.id(name)?);
            paths.push(format!("{at}/{id}"));
            paths.push(format!("{at}/{}", self.beside(&id)?));
            ids.push(id);
        }
        let stands = host.query(ask::Entries { paths }).await?;
        let found = asked.iter().zip(ids).zip(stands.chunks_exact(2));
        let found = found.map(|(((_, name), id), stands)| {
            let entry = stands[0].as_ref()?;
            let held = self.name_of(entry, &id, |_| stands[1].as_ref())?;
            (held == *name).then(|| Named {
                name: held,
                id,
                entry: entry.clone(),
            })
        });
        Ok(found.collect())
    }

    pub async fn list(&self, host: &H, below: &[String]) -> Result<Vec<Named>, Error> {
        let path = self.path(below)?;
        let mut entries = Vec::new();
        let mut page = files_contract::PageRequest::first(u64::from(PAGE));
        loop {
            let asked = ask::Folder {
                path: path.clone(),
                page: page.clone(),
            };
            let listed = host.query(asked).await?;
            entries.extend(listed.items);
            match listed.next {
                Some(next) => {
                    page = files_contract::PageRequest::resume(Some(next), u64::from(PAGE))
                }
                None => break,
            }
        }
        let id_of = |entry: &EntryRow| entry.path.rsplit('/').next().unwrap_or_default().to_owned();
        let beside: BTreeMap<String, &EntryRow> =
            entries.iter().map(|entry| (id_of(entry), entry)).collect();
        let mut shown = Vec::new();
        for entry in &entries {
            let id = id_of(entry);
            if let Some(name) = self.name_of(entry, &id, |id| beside.get(id).copied()) {
                shown.push(Named {
                    name,
                    id,
                    entry: entry.clone(),
                });
            }
        }
        shown.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(shown)
    }

    pub async fn read(
        &self,
        host: &H,
        named: &Named,
        limit: u64,
    ) -> Result<(Vec<u8>, bool), Error> {
        let NodeRow::File { size, .. } = &named.entry.node else {
            return Err(fault(format!("{} is not a file", named.name)));
        };
        let dek = self.dek(host, named).await?;
        let chunks = size.div_ceil(files_contract::CHUNK_SIZE);
        let wanted = chunks.min(limit.div_ceil(SEGMENT));
        let mut plain = Vec::new();
        for index in 0..wanted {
            let asked = ask::Read {
                path: named.entry.path.clone(),
                at: None,
                offset: index * files_contract::CHUNK_SIZE,
                len: files_contract::CHUNK_SIZE,
            };
            let read = host.query(asked).await?;
            let opened = segments::open(&dek, index, index + 1 == chunks, &read.bytes)
                .map_err(|_| fault(format!("{} does not open at chunk {index}", named.name)))?;
            plain.extend(opened);
        }
        let whole = wanted == chunks && plain.len() as u64 <= limit;
        plain.truncate(limit as usize);
        Ok((plain, whole))
    }
}

pub fn epoch_of(meta: &BTreeMap<String, String>) -> Option<u64> {
    meta.get(files_contract::sealed::EPOCH)?.parse().ok()
}
