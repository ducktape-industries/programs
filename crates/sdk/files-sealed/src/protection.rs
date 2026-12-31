//! What protects a path, found before any name below a seal is sent: the folder the account keeps now
//! and those set aside before it by their rows, any other asked from the top down, from `clear`, the
//! part of the path known to lie in the open. A path everyone may name gives none away, so there all
//! of it is asked at once (`Protection::at_once`). Only a group uses a published MLS member.
use std::rc::Rc;

use error::Error;
use files_contract::delivery::State;
use files_contract::{Change, Layout, NodeRow, SealedState, ask};
use futures::lock::Mutex;
use mls_view::{enrolled, offer_key_packages, ready};

use crate::contents::{self, Contents, History};
use crate::index::{self, Hit, Index};
use crate::settings::{Earlier, Seat, before, hold_earlier};
use crate::{
    Held, Named, Opened, Over, Plain, SecretHost, Slot, WriteHost, commit, inside, lost, opened,
    over, readers, secret, split,
};

/// This device as its account's sealed folders know it: its member, its key and the account's own
/// folder it opened last.
#[derive(Clone)]
pub struct Reader<H: SecretHost> {
    pub personal: Personal,
    pub chain: String,
    pub slot: Slot<H>,
    pub me: u64,
    pub signer: Vec<u8>,
}

pub type Personal = Rc<Mutex<Option<Rc<UserFiles>>>>;

pub struct UserFiles {
    history: History,
    index: Rc<Mutex<Index>>,
}

/// How this device stands to a seal: it opens the folder, or what keeps it shut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stands {
    Open,
    Unpublished,
    Waiting,
    Adding(u64),
    Behind,
    FolderKey,
    Settings,
    Anothers,
    Lost { key: Vec<u8>, reads: bool },
}

impl Stands {
    fn of(sealed: &SealedState) -> Stands {
        match (&sealed.behind, sealed.group.seated.len() as u64) {
            (None, _) => Stands::Open,
            (Some(_), 0) => Stands::Behind,
            (Some(_), seated) => Stands::Adding(seated),
        }
    }

    async fn waiting<H: SecretHost>(host: &H, sealed: &SealedState) -> Result<Stands, Error> {
        let (plan, targets) = crate::waiting(host, sealed).await?;
        Ok(
            match (plan.accounts(&targets) as u64, plan.removes.is_empty()) {
                (0, true) => Stands::Open,
                (0, false) => Stands::Behind,
                (adds, _) => Stands::Adding(adds),
            },
        )
    }
}

/// The seal a path is under, by who opens it.
pub enum Protection {
    Group(Box<SealedState>),
    Personal(State),
    Earlier(State, Option<String>),
    Account(String, Stands),
}

/// A seal with what opens it on this device in hand.
pub enum Ready<'a, H: SecretHost> {
    Group(&'a SealedState, &'a Reader<H>, Rc<Held<H>>),
    Personal(Rc<UserFiles>),
    Closed(Stands),
}

impl Protection {
    pub async fn at<H: SecretHost>(
        host: &H,
        reader: Option<u64>,
        path: &str,
        clear: &str,
    ) -> Result<Option<Self>, Error> {
        if path == "/" {
            return Ok(None);
        }
        if let Some(own) = Self::own(host, reader, path).await? {
            return Ok(Some(own));
        }
        let over = over(host, path, clear).await?;
        Ok(over.map(|over| Self::others(over, reader)))
    }

    /// What protects a path whose every name is known to lie in the open: a seal on it, or put on since.
    pub async fn at_once<H: SecretHost>(
        host: &H,
        reader: Option<u64>,
        path: &str,
    ) -> Result<Option<Self>, Error> {
        if path == "/" {
            return Ok(None);
        }
        let own = Self::own(host, reader, path);
        let (own, over) = futures::try_join!(own, over(host, path, path))?;
        Ok(own.or(over.map(|over| Self::others(over, reader))))
    }

    /// The folder `reader` keeps now, or set aside before it, where `path` is in it.
    async fn own<H: SecretHost>(
        host: &H,
        reader: Option<u64>,
        path: &str,
    ) -> Result<Option<Self>, Error> {
        let Some(account) = reader else {
            return Ok(None);
        };
        let now = host.query(ask::PersonalOf { account });
        let (now, before) = futures::try_join!(now, before(host, account))?;
        let newer = now.as_ref().map(|state| state.folder.clone());
        if let Some(state) = now.filter(|state| inside(&state.folder, path)) {
            return Ok(Some(Self::Personal(state)));
        }
        let mut before = before.into_iter();
        let set_aside = before.find(|state| inside(&state.folder, path));
        Ok(set_aside.map(|state| Self::Earlier(state, newer)))
    }

    fn others(over: Over, reader: Option<u64>) -> Self {
        match over {
            Over::Group(state) => Self::Group(state),
            Over::Account { folder, account } => {
                let stands = match reader == Some(account) {
                    true => Stands::Settings,
                    false => Stands::Anothers,
                };
                Self::Account(folder, stands)
            }
        }
    }

    /// The seal of the folder itself; None once it is sealed no more.
    pub async fn of<H: SecretHost>(
        host: &H,
        reader: u64,
        folder: &str,
    ) -> Result<Option<Self>, Error> {
        let sealed = Self::at(host, Some(reader), folder, folder).await?;
        Ok(sealed.filter(|seal| seal.folder() == folder))
    }

    pub fn folder(&self) -> &str {
        match self {
            Self::Group(state) => &state.folder,
            Self::Personal(state) | Self::Earlier(state, _) => &state.folder,
            Self::Account(folder, _) => folder,
        }
    }

    pub fn personal(&self) -> bool {
        !matches!(self, Self::Group(_))
    }

    /// The folder that took this one's place.
    pub async fn newer<H: SecretHost>(&self, host: &H) -> Result<Option<String>, Error> {
        match self {
            Self::Group(state) => {
                let path = state.folder.clone();
                host.query(ask::FolderBeside { path }).await
            }
            Self::Personal(_) | Self::Account(..) => Ok(None),
            Self::Earlier(_, newer) => Ok(newer.clone()),
        }
    }

    pub fn company(&self) -> bool {
        matches!(self, Self::Group(state) if state.sealed.layout == Layout::Company)
    }

    /// Whether the folder this device opens has every reader its policy names, and no other.
    pub async fn stands<H: SecretHost>(&self, host: &H) -> Result<Stands, Error> {
        let Self::Group(state) = self else {
            return Ok(Stands::Open);
        };
        match Stands::of(state) {
            Stands::Open => Stands::waiting(host, state).await,
            marked => Ok(marked),
        }
    }

    pub async fn prepare<'a, H: SecretHost>(
        &'a self,
        host: &H,
        device: Option<&'a Reader<H>>,
    ) -> Result<Ready<'a, H>, Error> {
        let Some(device) = device else {
            return Ok(Ready::Closed(match self {
                Self::Group(_) => Stands::Unpublished,
                Self::Personal(_) | Self::Earlier(..) => Stands::FolderKey,
                Self::Account(_, stands) => stands.clone(),
            }));
        };
        match self {
            Self::Account(_, stands) => Ok(Ready::Closed(stands.clone())),
            Self::Group(state) => {
                let held = ready(host, &device.slot, device.me).await?;
                Ok(Ready::Group(state, device, held))
            }
            Self::Personal(state) => personal(host, device, state).await,
            Self::Earlier(state, _) => earlier(host, device, state).await,
        }
    }
}

async fn earlier<'a, H: SecretHost>(
    host: &H,
    device: &Reader<H>,
    state: &State,
) -> Result<Ready<'a, H>, Error> {
    let seat = Seat {
        chain: device.chain.clone(),
        account: device.me,
        signer: device.signer.clone(),
    };
    match hold_earlier(host, seat, state.clone()).await? {
        Earlier::Held => personal(host, device, state).await,
        Earlier::Asked => Ok(Ready::Closed(Stands::FolderKey)),
        Earlier::Lost => Ok(Ready::Closed(Stands::Lost {
            key: state.personal.verifier.clone(),
            reads: true,
        })),
    }
}

async fn personal<'a, H: SecretHost>(
    host: &H,
    device: &Reader<H>,
    state: &State,
) -> Result<Ready<'a, H>, Error> {
    if device.me != state.personal.account || state.rotation_needed {
        return Ok(Ready::Closed(Stands::FolderKey));
    }
    let mut cache = device.personal.lock().await;
    let network = mls_view::network(&device.chain).into_bytes();
    if let Some(files) = cache.as_ref()
        && files.history.matches(&network, state)
    {
        return Ok(Ready::Personal(files.clone()));
    }
    let before = cache.take();
    let key = secret::<H, Contents>(host, &contents::slot(state)).await?;
    let Some(current) = key.filter(|key| key.opens(state)) else {
        return Ok(Ready::Closed(Stands::FolderKey));
    };
    let before = before.filter(|before| before.history.is_of(&network, &state.folder));
    let known = before.as_ref().map(|before| &before.history);
    let history = History::read(host, network, state, current, known).await?;
    let index = before.map(|before| before.index.clone());
    let files = Rc::new(UserFiles {
        history,
        index: index.unwrap_or_default(),
    });
    *cache = Some(files.clone());
    Ok(Ready::Personal(files))
}

impl<H: SecretHost> Ready<'_, H> {
    /// The folder opened, or what keeps this device out.
    pub async fn open(&self, host: &H) -> Result<Result<Opened<'_, H>, Stands>, Error> {
        match self {
            Self::Closed(stands) => Ok(Err(stands.clone())),
            Self::Personal(files) => Ok(Ok(files.history.opened()?)),
            Self::Group(state, device, held) => {
                if !enrolled(host, held, &device.signer).await? {
                    return Ok(Err(Stands::Unpublished));
                }
                offer_key_packages(host, held, &device.signer).await?;
                if let Some(opened) = opened(host, held, state).await? {
                    return Ok(Ok(opened));
                }
                if !lost(host, state).await? {
                    return Ok(Err(Stands::Waiting));
                }
                let readers = readers(host, &state.folder).await?;
                Ok(Err(Stands::Lost {
                    key: state.group.group_id.clone(),
                    reads: readers.contains(&device.me),
                }))
            }
        }
    }

    /// What this device's own index finds in the folder.
    pub async fn search(&self, host: &H, asked: &str) -> Result<Result<Vec<Hit>, Stands>, Error> {
        let writing = match self.open(host).await? {
            Ok(writing) => writing,
            Err(stands) => return Ok(Err(stands)),
        };
        match self {
            Self::Closed(stands) => Ok(Err(stands.clone())),
            Self::Personal(files) => {
                let mut index = files.index.lock().await;
                index.bring_up(host, &writing).await?;
                Ok(Ok(index.find(asked)))
            }
            Self::Group(state, _, held) => {
                let mut index = index::load(host, held, &state.folder).await?;
                if index.bring_up(host, &writing).await? {
                    index::keep(host, held, &state.folder, &index).await?;
                }
                Ok(Ok(index.find(asked)))
            }
        }
    }
}

/// The folder's seal once its readers are who its policy says: nothing new is written until then,
/// and what the person wrote goes with this press. None once the folder is sealed no more.
pub async fn up_to_date<H: SecretHost + WriteHost>(
    host: &H,
    device: &Reader<H>,
    folder: &str,
) -> Result<Option<Protection>, Error> {
    let sealed = Protection::of(host, device.me, folder).await?;
    let is_behind = matches!(&sealed, Some(Protection::Group(state)) if state.behind.is_some());
    if !is_behind {
        return Ok(sealed);
    }
    let held = ready(host, &device.slot, device.me).await?;
    commit(host, &held, folder).await?;
    Protection::of(host, device.me, folder).await
}

/// A change below a seal, by its paths in the clear.
pub enum Below<P> {
    Put { path: String, plain: P },
    Mkdir { path: String },
    Remove { path: String },
    Move { from: String, to: String },
}

/// Why a change below a seal was not made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unwritten {
    /// It names the sealed folder itself, or a path outside it.
    NotBelow,
    Gone(String),
    Refused(Error),
}

impl From<Error> for Unwritten {
    fn from(refusal: Error) -> Self {
        Unwritten::Refused(refusal)
    }
}

impl<H: SecretHost> Opened<'_, H> {
    /// What stands at a path in the clear.
    pub async fn entry(&self, host: &H, path: &str) -> Result<Option<Named>, Error> {
        let Some(asked) = split(&self.folder, path) else {
            return Ok(None);
        };
        let found = self.find(host, &[asked]).await?;
        Ok(found.into_iter().next().flatten())
    }

    async fn stands_at(&self, host: &H, path: &str) -> Result<(Vec<String>, Named), Unwritten> {
        let (below, _) = split(&self.folder, path).ok_or(Unwritten::NotBelow)?;
        let found = self.entry(host, path).await?;
        let named = found.ok_or_else(|| Unwritten::Gone(path.to_owned()))?;
        Ok((below, named))
    }
}

impl<H: SecretHost + WriteHost> Opened<'_, H> {
    /// The changes files takes for `changes`, in their order.
    pub async fn sealed<P: Plain<H>>(
        &self,
        host: &H,
        changes: Vec<Below<P>>,
    ) -> Result<Vec<Change>, Unwritten> {
        let mut sealed = Vec::new();
        for change in changes {
            match change {
                Below::Put { path, plain } => {
                    let (below, name) = split(&self.folder, &path).ok_or(Unwritten::NotBelow)?;
                    sealed.push(self.put(host, &below, &name, &plain).await?);
                }
                Below::Mkdir { path } => {
                    let (below, name) = split(&self.folder, &path).ok_or(Unwritten::NotBelow)?;
                    sealed.extend(self.mkdir(host, &below, &name).await?);
                }
                Below::Remove { path } => {
                    let (below, named) = self.stands_at(host, &path).await?;
                    let is_a_folder = matches!(named.entry.node, NodeRow::Dir { .. });
                    sealed.extend(self.remove(&below, &named.name, is_a_folder)?);
                }
                Below::Move { from, to } => {
                    let (_, named) = self.stands_at(host, &from).await?;
                    let (below, name) = split(&self.folder, &to).ok_or(Unwritten::NotBelow)?;
                    sealed.extend(self.moved(host, &named, &below, &name).await?);
                }
            }
        }
        Ok(sealed)
    }
}
