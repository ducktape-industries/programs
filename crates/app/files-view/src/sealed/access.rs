//! What protects a path, found before any name below a seal is sent: the folder the account keeps now
//! and those set aside before it by their rows, any other asked from the top down, from `clear`, the
//! part of the path known to lie in the open. Only a group uses a published MLS member.
use std::rc::Rc;

use files_contract::delivery::State;
use files_contract::{Layout, SealedState};
use files_sealed::contents::{self, Contents, History};
use files_sealed::index::{self, Hit, Index};
use files_sealed::settings::{Earlier, Seat, before, hold_earlier};
use futures::lock::Mutex;
use view::prelude::*;

use super::{Held, Over, Writing};
use crate::sealing::{Device, Stands};
use crate::state::ROOT;
use crate::words;

pub(crate) type Personal = Rc<Mutex<Option<Rc<UserFiles>>>>;

pub(crate) struct UserFiles {
    history: History,
    index: Rc<Mutex<Index>>,
}

pub(crate) enum Protection {
    Group(Box<SealedState>),
    Personal(State),
    Earlier(State, Option<String>),
    Account(String, Stands),
}

pub(crate) enum Ready<'a> {
    Group(&'a SealedState, &'a Device, Rc<Held>),
    Personal(Rc<UserFiles>),
    Closed(Stands),
}

fn personal_of(account: u64) -> files_contract::ask::PersonalOf {
    files_contract::ask::PersonalOf { account }
}

impl Protection {
    pub(crate) async fn at(
        host: &Host,
        reader: Option<u64>,
        path: &str,
        clear: &str,
    ) -> Result<Option<Self>, Error> {
        if path == ROOT {
            return Ok(None);
        }
        if let Some(account) = reader {
            let kept = futures::try_join!(host.query(personal_of(account)), before(host, account));
            let (now, before) = kept?;
            let newer = now.as_ref().map(|state| state.folder.clone());
            if let Some(state) = now.filter(|state| super::inside(&state.folder, path)) {
                return Ok(Some(Self::Personal(state)));
            }
            let mut before = before.into_iter();
            if let Some(state) = before.find(|state| super::inside(&state.folder, path)) {
                return Ok(Some(Self::Earlier(state, newer)));
            }
        }
        match super::over(host, path, clear).await? {
            None => Ok(None),
            Some(Over::Group(state)) => Ok(Some(Self::Group(state))),
            Some(Over::Account { folder, account }) => {
                let stands = match reader == Some(account) {
                    true => Stands::Settings,
                    false => Stands::Anothers,
                };
                Ok(Some(Self::Account(folder, stands)))
            }
        }
    }

    pub(crate) fn folder(&self) -> &str {
        match self {
            Self::Group(state) => &state.folder,
            Self::Personal(state) | Self::Earlier(state, _) => &state.folder,
            Self::Account(folder, _) => folder,
        }
    }

    pub(crate) fn personal(&self) -> bool {
        !matches!(self, Self::Group(_))
    }

    pub(crate) async fn newer(&self, host: &Host) -> Result<Option<String>, Error> {
        match self {
            Self::Group(state) => {
                let path = state.folder.clone();
                host.query(files_contract::ask::FolderBeside { path }).await
            }
            Self::Personal(_) | Self::Account(..) => Ok(None),
            Self::Earlier(_, newer) => Ok(newer.clone()),
        }
    }

    pub(crate) fn company(&self) -> bool {
        matches!(self, Self::Group(state) if state.sealed.layout == Layout::Company)
    }

    pub(crate) async fn prepare<'a>(
        &'a self,
        host: &Host,
        device: Option<&'a Device>,
    ) -> Result<Ready<'a>, Error> {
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
                let held = super::ready(host, &device.slot, device.me).await?;
                Ok(Ready::Group(state, device, held))
            }
            Self::Personal(state) => personal(host, device, state).await,
            Self::Earlier(state, _) => earlier(host, device, state).await,
        }
    }
}

async fn earlier<'a>(host: &Host, device: &Device, state: &State) -> Result<Ready<'a>, Error> {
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

async fn personal<'a>(host: &Host, device: &Device, state: &State) -> Result<Ready<'a>, Error> {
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
    let key = view::store::secret_get::<Contents>(host, &contents::slot(state)).await?;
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

impl Ready<'_> {
    pub(crate) async fn open(&self, host: &Host) -> Result<Result<Writing<'_>, Stands>, Error> {
        match self {
            Self::Closed(stands) => Ok(Err(stands.clone())),
            Self::Personal(files) => Ok(Ok(files.history.opened()?)),
            Self::Group(state, device, held) => {
                if !super::enrolled(host, held, &device.signer).await? {
                    return Ok(Err(Stands::Unpublished));
                }
                super::offer_key_packages(host, held, &device.signer).await?;
                if let Some(opened) = files_sealed::opened(host, held, state).await? {
                    return Ok(Ok(opened));
                }
                if !files_sealed::lost(host, state).await? {
                    return Ok(Err(Stands::Waiting));
                }
                let readers = files_sealed::readers(host, &state.folder).await?;
                Ok(Err(Stands::Lost {
                    key: state.group.group_id.clone(),
                    reads: readers.contains(&device.me),
                }))
            }
        }
    }

    pub(crate) async fn writing(&self, host: &Host) -> Result<Writing<'_>, Error> {
        self.open(host)
            .await?
            .map_err(|_| Error::new("wrong_state", words::SEALED_WAITING))
    }

    pub(crate) async fn search(&self, host: &Host, asked: &str) -> Result<Vec<Hit>, Error> {
        let writing = self
            .open(host)
            .await?
            .map_err(|_| Error::new("wrong_state", words::SEALED_WAITING))?;
        match self {
            Self::Personal(files) => {
                let mut index = files.index.lock().await;
                index.bring_up(host, &writing).await?;
                Ok(index.find(asked))
            }
            Self::Group(state, _, held) => {
                let mut index = index::load(host, held, &state.folder).await?;
                if index.bring_up(host, &writing).await? {
                    index::keep(host, held, &state.folder, &index).await?;
                }
                Ok(index.find(asked))
            }
            Self::Closed(_) => Err(Error::new("wrong_state", words::SEALED_WAITING)),
        }
    }
}
