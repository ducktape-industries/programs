//! Custody of one program's personal folder key on this device: found the folder, ask for its key
//! once Files lets this registration, adopt a delivered key, hand it to the account's other
//! registrations and replace it after a departure. Each step answers what it did.
use std::collections::BTreeMap;

use error::Error;
use files_contract::delivery::{Admission, Grant, Kem, State};
use files_contract::{Op, ask};
use mls_view::mls_keys::Store as _;
use rand_chacha::ChaCha20Rng;
use rand_core::SeedableRng;
use sha2::{Digest, Sha256};
use view::prelude::*;

use super::envelope::Keys;
use super::{Row, Seat};
use crate::contents::Link;
use crate::crypt::{self, Folder, Secret};
use crate::delivery::{ReceivingKey, deliver};
use crate::personal::Key;
use crate::{FilesHost, PAGE, fault};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub network: Vec<u8>,
    pub account: u64,
    pub admission: Admission,
}

impl Device {
    pub async fn of(host: &Host, seat: Seat) -> Result<Self, Error> {
        let generation = host
            .query(identity_contract::ask::Generation {
                key: seat.signer.clone(),
            })
            .await?;
        Ok(Self {
            network: mls_view::network(&seat.chain).into_bytes(),
            account: seat.account,
            admission: Admission {
                signer: seat.signer,
                generation,
            },
        })
    }
}

const RECEIVES: Kem = Kem::MlKem768;

pub(super) async fn turn(
    host: &Host,
    program: &str,
) -> Result<Option<<Host as mls_view::mls_keys::Store>::Turn>, Error> {
    Ok(match host.shares_turns().await {
        true => Some(host.turn(&format!("files-settings/{program}")).await?),
        false => None,
    })
}

pub enum Custody {
    Founded,
    Asked(State),
    Rotated(State),
    Held(Keys),
}

struct Slot(String);

impl Slot {
    fn new(device: &Device, folder: &str, epoch: u64) -> Result<Self, Error> {
        let at = (
            &device.network,
            device.account,
            folder,
            &device.admission,
            epoch,
        );
        let label = Sha256::digest(borsh::to_vec(&at).map_err(fault)?);
        Ok(Self(format!("files-settings/{}", crypt::hex(&label))))
    }

    fn name(&self, kind: &str) -> String {
        format!("{}:{kind}", self.0)
    }

    async fn read(&self, host: &Host, kind: &str) -> Result<Option<Vec<u8>>, Error> {
        view::store::secret_get::<Vec<u8>>(host, &self.name(kind)).await
    }

    async fn keep(&self, host: &Host, kind: &str, value: Option<&Vec<u8>>) -> Result<(), Error> {
        view::store::secret_set(host, &self.name(kind), value).await
    }

    fn label(verifier: &[u8]) -> String {
        crypt::hex(&Sha256::digest(verifier))
    }

    async fn candidate(&self, host: &Host, verifier: &[u8]) -> Result<Option<Secret>, Error> {
        let Some(bytes) = self.read(host, &Self::label(verifier)).await? else {
            return Ok(None);
        };
        let secret = bytes
            .try_into()
            .map_err(|_| fault("a kept folder key has another length"))?;
        Ok(Some(secret))
    }

    async fn holds(
        &self,
        host: &Host,
        device: &Device,
        state: &State,
    ) -> Result<Option<Secret>, Error> {
        let kept = self.candidate(host, &state.personal.verifier).await?;
        Ok(kept.filter(|secret| Key::restore(&device.network, state, *secret).is_ok()))
    }

    async fn asked(&self, host: &Host) -> Result<Option<ReceivingKey>, Error> {
        let kept = self.read(host, "request").await?;
        kept.map(|bytes| ReceivingKey::restore(RECEIVES, &bytes))
            .transpose()
    }

    async fn adopt(&self, host: &Host, verifier: &[u8], secret: &Secret) -> Result<(), Error> {
        self.keep(host, &Self::label(verifier), Some(&secret.to_vec()))
            .await
    }
}

pub async fn seal_rows(
    host: &Host,
    keys: &Keys,
    names_and_contents: Vec<(Vec<u8>, Vec<u8>)>,
) -> Result<Vec<Row>, Error> {
    keys.seal_rows(host.random32().await?, names_and_contents)
}

async fn random(host: &Host) -> Result<ChaCha20Rng, Error> {
    Ok(ChaCha20Rng::from_seed(host.random32().await?))
}

async fn free(host: &Host, device: &Device, program: &str) -> Result<String, Error> {
    let accounts = vec![device.account];
    let homes = host.query(ask::Homes { accounts }).await?;
    let Some(home) = homes.into_iter().next().flatten() else {
        return Err(fault("this account has no home to found its folder in"));
    };
    let mut path = match program {
        super::FILES => format!("{home}/Personal"),
        program => format!("{home}/Personal-{program}"),
    };
    let (_, taken) = host
        .query(ask::Stat {
            path: path.clone(),
            at: None,
        })
        .await?;
    if taken.is_some() {
        let salt = host.random32().await?;
        path.push('-');
        path.push_str(&crypt::hex(&salt[..8]));
    }
    Ok(path)
}

async fn found(host: &Host, device: &Device, program: &str) -> Result<(), Error> {
    let path = free(host, device, program).await?;
    let folder = Folder {
        network: &device.network,
        path: &path,
    };
    let key = Key::generate(folder, &mut random(host).await?);
    let first = key.establish(device.account, &device.admission)?;
    Slot::new(device, &path, 0)?
        .adopt(host, &first.verifier, key.secret())
        .await?;
    let op = Op::SealProgramPersonal {
        path: path.clone(),
        program: program.to_owned(),
        key: first,
    };
    host.submit_files(op).await?;
    Ok(())
}

async fn adopt_delivered(
    host: &Host,
    device: &Device,
    state: &State,
    slot: &Slot,
    receiving: &ReceivingKey,
) -> Result<Option<Secret>, Error> {
    let epoch = state.personal.epoch;
    let granted = host
        .query(ask::FolderGrant {
            path: state.folder.clone(),
            epoch,
            signer: device.admission.signer.clone(),
        })
        .await?;
    let Some(grant) = granted else {
        return Ok(None);
    };
    let asked = &grant.request;
    let ours = asked.recipient == receiving.recipient()
        && asked.device == device.admission
        && asked.account == device.account
        && asked.folder == state.folder
        && asked.epoch == epoch;
    if !ours {
        return Ok(None);
    }
    let secret = receiving.receive(&device.network, asked, &grant.envelope)?;
    Key::restore(&device.network, state, secret)?;
    slot.adopt(host, &state.personal.verifier, &secret).await?;
    slot.keep(host, "request", None).await?;
    Ok(Some(secret))
}

async fn request(host: &Host, device: &Device, state: &State) -> Result<Option<Secret>, Error> {
    let path = state.folder.clone();
    let epoch = state.personal.epoch;
    let slot = Slot::new(device, &path, epoch)?;
    let receiving = match slot.asked(host).await? {
        Some(key) => key,
        None => {
            let key = ReceivingKey::generate(RECEIVES, &mut random(host).await?);
            slot.keep(host, "request", Some(&key.secret().to_vec()))
                .await?;
            key
        }
    };
    if let Some(secret) = adopt_delivered(host, device, state, &slot, &receiving).await? {
        return Ok(Some(secret));
    }
    let recipient = receiving.recipient();
    let signer = device.admission.signer.clone();
    let pending = host
        .query(ask::FolderRequest {
            path: path.clone(),
            epoch,
            signer,
        })
        .await?;
    let waiting = pending
        .is_some_and(|asked| asked.device == device.admission && asked.recipient == recipient);
    if !waiting {
        let op = Op::RequestFolderKey {
            path,
            epoch,
            recipient,
        };
        host.submit_files(op).await?;
    }
    Ok(None)
}

async fn hand_over(
    host: &Host,
    device: &Device,
    state: &State,
    secret: &Secret,
) -> Result<(), Error> {
    let path = &state.folder;
    let epoch = state.personal.epoch;
    let mut page = files_contract::PageRequest::default();
    loop {
        let asked = ask::FolderRequests {
            path: path.clone(),
            epoch,
            page: page.clone(),
        };
        let pending = host.query(asked).await?;
        let mut random = random(host).await?;
        let mut answers = Vec::new();
        for request in pending.items {
            let envelope = deliver(&device.network, &request, secret, &mut random)?;
            answers.push(Grant { request, envelope });
        }
        if !answers.is_empty() {
            let op = Op::DeliverFolderKeys {
                path: path.clone(),
                epoch,
                answers,
            };
            host.submit_files(op).await?;
        }
        let Some(after) = pending.next else {
            return Ok(());
        };
        page.after = Some(after);
    }
}

async fn preceding(
    host: &Host,
    device: &Device,
    state: State,
    secret: Secret,
) -> Result<Keys, Error> {
    let mut keys = BTreeMap::from([(state.personal.epoch, secret)]);
    let folder = Folder {
        network: &device.network,
        path: &state.folder,
    };
    let mut epoch = state.personal.epoch;
    let mut key = secret;
    while epoch > 0 {
        let limit = u64::from(PAGE).min(epoch);
        let asked = ask::Chain {
            path: state.folder.clone(),
            from: epoch - limit + 1,
            limit: limit as u32,
        };
        let links = host.query(asked).await?;
        if links.len() != limit as usize {
            return Err(fault("missing preceding folder key"));
        }
        for (at, link) in links.into_iter().rev() {
            if at != epoch {
                return Err(fault("folder epoch changed"));
            }
            epoch -= 1;
            key = Link::previous(&folder, &key, epoch, &link)
                .ok_or_else(|| fault("folder key chain did not authenticate"))?;
            keys.insert(epoch, key);
        }
    }
    Ok(Keys {
        network: device.network.clone(),
        state,
        keys,
    })
}

pub async fn folder(host: &Host, device: &Device, program: &str) -> Result<Option<State>, Error> {
    let asked = ask::ProgramPersonalOf {
        account: device.account,
        program: program.to_owned(),
    };
    host.query(asked).await
}

pub async fn held(
    host: &Host,
    device: &Device,
    program: &str,
    state: State,
) -> Result<Option<Keys>, Error> {
    let _turn = turn(host, program).await?;
    let slot = Slot::new(device, &state.folder, state.personal.epoch)?;
    let secret = match slot.holds(host, device, &state).await? {
        Some(secret) => Some(secret),
        None => match slot.asked(host).await? {
            Some(receiving) => adopt_delivered(host, device, &state, &slot, &receiving).await?,
            None => None,
        },
    };
    match secret {
        Some(secret) => Ok(Some(preceding(host, device, state, secret).await?)),
        None => Ok(None),
    }
}

pub async fn hold(host: &Host, device: &Device, program: &str) -> Result<Custody, Error> {
    let state = match folder(host, device, program).await? {
        Some(state) => state,
        None => {
            found(host, device, program).await?;
            match folder(host, device, program).await? {
                Some(state) => state,
                None => return Ok(Custody::Founded),
            }
        }
    };
    if state.personal.account != device.account {
        return Err(fault("not this account's personal folder"));
    }
    let epoch = state.personal.epoch;
    let slot = Slot::new(device, &state.folder, epoch)?;
    let secret = match slot.holds(host, device, &state).await? {
        Some(secret) => secret,
        None => match request(host, device, &state).await? {
            Some(secret) => secret,
            None => return Ok(Custody::Asked(state)),
        },
    };
    if state.rotation_needed {
        let old = Key::restore(&device.network, &state, secret)?;
        let (next, change) =
            old.rotate(&state.personal, &device.admission, &mut random(host).await?)?;
        Slot::new(device, &state.folder, epoch + 1)?
            .adopt(host, &change.verifier, next.secret())
            .await?;
        let op = Op::RotateFolderKey {
            path: state.folder.clone(),
            change,
        };
        host.submit_files(op).await?;
        return Ok(Custody::Rotated(state));
    }
    hand_over(host, device, &state, &secret).await?;
    Ok(Custody::Held(preceding(host, device, state, secret).await?))
}
