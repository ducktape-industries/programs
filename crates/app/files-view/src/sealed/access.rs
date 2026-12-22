//! Identify the account's own seal before sending a path to Files. Only a group uses a
//! published MLS member. A personal folder waits for the scoped secret from the account store.
use std::rc::Rc;

use files_contract::delivery::State;
use files_contract::{Layout, SealedState};
use files_sealed::contents::{self, Contents, History};
use files_sealed::index::{self, Hit, Index};
use futures::lock::Mutex;
use view::prelude::*;

use super::{Held, Writing, random32};
use crate::sealing::{Device, Stands};
use crate::state::ROOT;
use crate::words;

pub(crate) type Personal = Rc<Mutex<Option<Rc<UserFiles>>>>;

pub(crate) struct UserFiles {
    history: History,
    index: Mutex<Index>,
}

pub(crate) enum Protection {
    Group(Box<SealedState>),
    Personal(State),
}

pub(crate) enum Ready<'a> {
    Group(&'a SealedState, &'a Device, Rc<Held>),
    Personal(Rc<UserFiles>),
    Closed(Stands),
}

fn personal_of(account: u64) -> files_contract::ask::PersonalOf {
    files_contract::ask::PersonalOf { account }
}

fn inside(folder: &str, path: &str) -> bool {
    path.strip_prefix(folder)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

impl Protection {
    pub(crate) async fn at(
        host: &Host,
        reader: Option<u64>,
        path: &str,
    ) -> Result<Option<Self>, Error> {
        if path == ROOT {
            return Ok(None);
        }
        if let Some(account) = reader
            && let Some(state) = host.query(personal_of(account)).await?
            && inside(&state.folder, path)
        {
            return Ok(Some(Self::Personal(state)));
        }
        Ok(super::state(host, path)
            .await?
            .map(|state| Self::Group(Box::new(state))))
    }

    pub(crate) fn folder(&self) -> &str {
        match self {
            Self::Group(state) => &state.folder,
            Self::Personal(state) => &state.folder,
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
                Self::Personal(_) => Stands::FolderKey,
            }));
        };
        match self {
            Self::Group(state) => {
                let held = super::ready(host, &device.slot, device.me).await?;
                Ok(Ready::Group(state, device, held))
            }
            Self::Personal(state) => personal(host, device, state).await,
        }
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
    *cache = None;
    let key = view::store::secret_get::<Contents>(host, &contents::slot(state)).await?;
    let Some(current) = key.filter(|key| key.opens(state)) else {
        return Ok(Ready::Closed(Stands::FolderKey));
    };
    let history = History::read(host, network, state, current).await?;
    let files = Rc::new(UserFiles {
        history,
        index: Mutex::default(),
    });
    *cache = Some(files.clone());
    Ok(Ready::Personal(files))
}

impl Ready<'_> {
    pub(crate) async fn open(&self, host: &Host) -> Result<Result<Writing<'_>, Stands>, Error> {
        match self {
            Self::Closed(stands) => Ok(Err(stands.clone())),
            Self::Personal(files) => Ok(Ok(Writing(files.history.opened()?))),
            Self::Group(state, device, held) => {
                if !super::is_live(host, &device.slot, device.me, &device.signer).await? {
                    return Ok(Err(Stands::Unpublished));
                }
                Ok(super::opened(host, held, state)
                    .await?
                    .ok_or(Stands::Waiting))
            }
        }
    }

    pub(crate) async fn writing(&self, host: &Host) -> Result<Writing<'_>, Error> {
        let writing = self
            .open(host)
            .await?
            .map_err(|_| Error::new("wrong_state", words::SEALED_WAITING))?;
        if matches!(self, Self::Personal(_)) && !mls_member::random::seeded() {
            mls_member::random::seed(random32(host).await?);
        }
        Ok(writing)
    }

    pub(crate) async fn search(&self, host: &Host, asked: &str) -> Result<Vec<Hit>, Error> {
        let writing = self
            .open(host)
            .await?
            .map_err(|_| Error::new("wrong_state", words::SEALED_WAITING))?;
        match self {
            Self::Personal(files) => {
                let mut index = files.index.lock().await;
                index.bring_up(host, &*writing).await?;
                Ok(index.find(asked))
            }
            Self::Group(state, _, held) => {
                let mut index = index::load(host, held, &state.folder).await?;
                if index.bring_up(host, &*writing).await? {
                    index::keep(host, held, &state.folder, &index).await?;
                }
                Ok(index.find(asked))
            }
            Self::Closed(_) => Err(Error::new("wrong_state", words::SEALED_WAITING)),
        }
    }
}
