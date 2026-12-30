//! Custody of one program's personal folder key on this device: found the folder, ask for its key
//! once Files lets this registration, adopt a delivered key, hand it to the account's other
//! registrations, replace it after a departure, and close a folder whose key no registration is left
//! to hand over, or start another in its place. Each step answers what it did.
use std::collections::BTreeMap;

use error::{Error, code};
use files_contract::delivery::{Admission, FolderKey, Grant, Kem, Request, State};
use files_contract::{Op, ask};
use rand_chacha::ChaCha20Rng;
use rand_core::SeedableRng;
use sha2::{Digest, Sha256};

use super::Row;
use super::envelope::Keys;
use crate::contents::{Link, Walked};
use crate::crypt::{self, Folder, Secret};
use crate::delivery::{ReceivingKey, deliver};
use crate::personal::Key;
use crate::{SecretHost, fault, secret, set_secret};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seat {
    pub chain: String,
    pub account: u64,
    pub signer: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub network: Vec<u8>,
    pub account: u64,
    pub admission: Admission,
}

impl Device {
    pub async fn of<H: SecretHost>(host: &H, seat: Seat) -> Result<Self, Error> {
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

/// The code of a pass that failed because this network runs no Files, or one that does not know what
/// the pass asks.
pub(super) const CANNOT_SHARE: &str = "files_cannot_share";

/// What Files answers a pass. Everything asked here is well formed, so a question Files refuses as
/// invalid is one the Files that runs does not know.
pub(super) async fn files<H: SecretHost, A>(host: &H, asked: A) -> Result<A::Reply, Error>
where
    A: program::Ask + 'static,
{
    let answered = host.query(asked).await;
    answered.map_err(|refused| match refused.code.as_str() {
        code::INVALID_INPUT | code::UNKNOWN_PROGRAM => Error::new(CANNOT_SHARE, refused.message),
        _ => refused,
    })
}

const RECEIVES: Kem = Kem::MlKem768;

pub(super) async fn turn<H: SecretHost>(host: &H, program: &str) -> Result<Option<H::Turn>, Error> {
    turn_at(host, &format!("files-settings/{program}")).await
}

pub(super) async fn turn_at<H: SecretHost>(host: &H, key: &str) -> Result<Option<H::Turn>, Error> {
    Ok(match host.shares_turns().await {
        true => Some(host.turn(key).await?),
        false => None,
    })
}

pub enum Custody {
    Founded,
    Asked(State),
    /// Nobody who acts for the account holds the folder's key.
    Lost(State),
    /// This very registration was given the folder's key and does not have it, and no other of the
    /// account's was. An app on a copy of this computer may hold it, and hands it over once it sees
    /// that it was asked for; or this device held it before it was restored from a backup, and nobody
    /// does. Nothing tells the two apart, so this device asks, and only its person starts another
    /// folder in its place: by a press, or by opening the settings again while nobody has answered
    /// ([`is_unanswered`]).
    Taken(State),
    Rotated(State),
    Held(Keys, Vec<PassedOver>),
}

pub struct PassedOver {
    pub what: String,
    pub why: Error,
}

enum Answer {
    Key(Secret),
    Moved(Secret),
    Pending,
    Taken,
    Lost,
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

    async fn read<H: SecretHost>(&self, host: &H, kind: &str) -> Result<Option<Vec<u8>>, Error> {
        secret(host, &self.name(kind)).await
    }

    async fn keep<H: SecretHost>(
        &self,
        host: &H,
        kind: &str,
        value: Option<&Vec<u8>>,
    ) -> Result<(), Error> {
        set_secret(host, &self.name(kind), value).await
    }

    fn label(verifier: &[u8]) -> String {
        crypt::hex(&Sha256::digest(verifier))
    }

    async fn holds<H: SecretHost>(
        &self,
        host: &H,
        verifier: &[u8],
    ) -> Result<Option<Secret>, Error> {
        let Some(bytes) = self.read(host, &Self::label(verifier)).await? else {
            return Ok(None);
        };
        let secret = bytes
            .try_into()
            .map_err(|_| fault("a kept folder key has another length"))?;
        Ok(Some(secret))
    }

    async fn asked<H: SecretHost>(&self, host: &H) -> Result<Option<ReceivingKey>, Error> {
        let kept = self.read(host, "request").await?;
        kept.map(|bytes| ReceivingKey::restore(RECEIVES, &bytes))
            .transpose()
    }

    async fn adopt<H: SecretHost>(
        &self,
        host: &H,
        verifier: &[u8],
        secret: &Secret,
    ) -> Result<(), Error> {
        self.keep(host, &Self::label(verifier), Some(&secret.to_vec()))
            .await
    }
}

pub async fn seal_rows<H: SecretHost>(
    host: &H,
    keys: &Keys,
    names_and_contents: Vec<(Vec<u8>, Vec<u8>)>,
) -> Result<Vec<Row>, Error> {
    keys.seal_rows(host.random32().await?, names_and_contents)
}

async fn kept<H: SecretHost>(
    host: &H,
    device: &Device,
    state: &State,
) -> Result<Option<Secret>, Error> {
    let slot = Slot::new(device, &state.folder, state.personal.epoch)?;
    slot.holds(host, &state.personal.verifier).await
}

async fn kept_or_asked<H: SecretHost>(
    host: &H,
    device: &Device,
    state: &State,
) -> Result<Answer, Error> {
    let mut page = files_contract::PageRequest::default();
    let mut asked_of = false;
    let mut is_taken = false;
    loop {
        let asked = ask::FolderHolders {
            path: state.folder.clone(),
            page: page.clone(),
        };
        let holders = files(host, asked).await?;
        for holder in holders.items {
            let Some(holder) = holder.read() else {
                asked_of = true;
                continue;
            };
            let earlier = Device {
                admission: holder.device,
                ..device.clone()
            };
            if let Some(secret) = kept(host, &earlier, state).await? {
                return Ok(Answer::Moved(secret));
            }
            let another = earlier.admission.signer != device.admission.signer;
            asked_of |= holder.acts && another;
            is_taken |= holder.acts && earlier.admission == device.admission;
        }
        match holders.next {
            Some(after) => page.after = Some(after),
            None if asked_of => return Ok(Answer::Pending),
            None if is_taken => return Ok(Answer::Taken),
            None => return Ok(Answer::Lost),
        }
    }
}

async fn random<H: SecretHost>(host: &H) -> Result<ChaCha20Rng, Error> {
    Ok(ChaCha20Rng::from_seed(host.random32().await?))
}

async fn free<H: SecretHost>(host: &H, device: &Device, program: &str) -> Result<String, Error> {
    let accounts = vec![device.account];
    let homes = files(host, ask::Homes { accounts }).await?;
    let Some(home) = homes.into_iter().next().flatten() else {
        return Err(fault("this account has no home to found its folder in"));
    };
    let first = match program {
        super::FILES => format!("{home}/Personal"),
        program => format!("{home}/Personal-{program}"),
    };
    crate::next_free(host, &first).await
}

async fn first_key<H: SecretHost>(
    host: &H,
    device: &Device,
    path: &str,
) -> Result<FolderKey, Error> {
    let folder = Folder {
        network: &device.network,
        path,
    };
    let key = Key::generate(folder, &mut random(host).await?);
    let first = key.establish(device.account, &device.admission)?;
    Slot::new(device, path, 0)?
        .adopt(host, &first.verifier, key.secret())
        .await?;
    Ok(first)
}

async fn found<H: SecretHost>(host: &H, device: &Device, program: &str) -> Result<(), Error> {
    let path = free(host, device, program).await?;
    let key = first_key(host, device, &path).await?;
    let op = Op::SealProgramPersonal {
        path,
        program: program.to_owned(),
        key,
    };
    host.submit_files(op).await.map(|_| ())
}

pub async fn beside<H: SecretHost>(
    host: &H,
    device: &Device,
    program: &str,
    state: State,
) -> Result<(), Error> {
    let to = free(host, device, program).await?;
    let first = first_key(host, device, &to).await?;
    let op = Op::SealPersonalBeside {
        path: state.folder,
        key: state.personal.verifier,
        to,
        first,
    };
    host.submit_files(op).await.map(|_| ())
}

async fn adopt_delivered<H: SecretHost>(
    host: &H,
    device: &Device,
    state: &State,
    slot: &Slot,
    receiving: &ReceivingKey,
) -> Result<Option<Secret>, Error> {
    let epoch = state.personal.epoch;
    let granted = files(
        host,
        ask::FolderGrant {
            path: state.folder.clone(),
            epoch,
            signer: device.admission.signer.clone(),
        },
    )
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

/// What stands in this registration's name of what was asked for the folder's key and not answered.
async fn asked_for<H: SecretHost>(
    host: &H,
    device: &Device,
    state: &State,
) -> Result<Option<Request>, Error> {
    let asked = ask::FolderRequest {
        path: state.folder.clone(),
        epoch: state.personal.epoch,
        signer: device.admission.signer.clone(),
    };
    let standing = files(host, asked).await?;
    Ok(standing.filter(|asked| asked.device == device.admission))
}

/// Whether this device lacks the key of the program's folder and it was asked for already, in the name
/// of this registration, with no answer yet. Read before this device asks, it says that an app which
/// holds the key had since then to answer and did not.
pub async fn is_unanswered<H: SecretHost>(
    host: &H,
    device: &Device,
    program: &str,
) -> Result<bool, Error> {
    let Some(state) = folder(host, device, program).await? else {
        return Ok(false);
    };
    if kept(host, device, &state).await?.is_some() {
        return Ok(false);
    }
    Ok(asked_for(host, device, &state).await?.is_some())
}

async fn request<H: SecretHost>(host: &H, device: &Device, state: &State) -> Result<Answer, Error> {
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
        return Ok(Answer::Key(secret));
    }
    let recipient = receiving.recipient();
    let standing = kept_or_asked(host, device, state).await?;
    if !matches!(standing, Answer::Pending | Answer::Taken) {
        return Ok(standing);
    }
    let pending = asked_for(host, device, state).await?;
    let waiting = pending.is_some_and(|asked| asked.recipient == recipient);
    if !waiting {
        let op = Op::RequestFolderKey {
            path,
            epoch,
            recipient,
        };
        host.submit_files(op).await?;
    }
    Ok(standing)
}

async fn hand_over<H: SecretHost>(
    host: &H,
    device: &Device,
    state: &State,
    secret: &Secret,
) -> Result<Vec<PassedOver>, Error> {
    let path = &state.folder;
    let epoch = state.personal.epoch;
    let mut page = files_contract::PageRequest::default();
    let mut passed = Vec::new();
    loop {
        let asked = ask::FolderRequests {
            path: path.clone(),
            epoch,
            page: page.clone(),
        };
        let pending = files(host, asked).await?;
        let mut random = random(host).await?;
        let mut answers = Vec::new();
        for request in pending.items {
            match deliver(&device.network, &request, secret, &mut random) {
                Ok(envelope) => answers.push(Grant { request, envelope }),
                Err(why) => passed.push(PassedOver {
                    what: format!("the request of {}", crypt::hex(&request.device.signer)),
                    why,
                }),
            }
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
            return Ok(passed);
        };
        page.after = Some(after);
    }
}

async fn preceding<H: SecretHost>(
    host: &H,
    device: &Device,
    state: State,
    secret: Secret,
    before: Option<&Keys>,
) -> Result<Keys, Error> {
    let mut keys = BTreeMap::from([(state.personal.epoch, secret)]);
    let same = |before: &&Keys| {
        (&before.network, &before.state.folder) == (&device.network, &state.folder)
    };
    let walked = Walked::new(before.filter(same).map(|before| &before.keys));
    let folder = Folder {
        network: &device.network,
        path: &state.folder,
    };
    let mut epoch = state.personal.epoch;
    let mut key = secret;
    while epoch > 0 {
        if let Some(below) = walked.below(epoch, &key) {
            keys.extend(below);
            break;
        }
        let from = walked.links_from(epoch);
        let limit = epoch - from + 1;
        let asked = ask::Chain {
            path: state.folder.clone(),
            from,
            limit: limit as u32,
        };
        let links = files(host, asked).await?;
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

pub async fn folder<H: SecretHost>(
    host: &H,
    device: &Device,
    program: &str,
) -> Result<Option<State>, Error> {
    let asked = ask::ProgramPersonalOf {
        account: device.account,
        program: program.to_owned(),
    };
    files(host, asked).await
}

pub async fn close<H: SecretHost>(host: &H, state: State) -> Result<(), Error> {
    crate::close(host, &state.folder, state.personal.verifier).await
}

pub async fn held<H: SecretHost>(
    host: &H,
    device: &Device,
    program: &str,
    state: State,
) -> Result<Option<Keys>, Error> {
    let _turn = turn(host, program).await?;
    let slot = Slot::new(device, &state.folder, state.personal.epoch)?;
    let secret = match slot.holds(host, &state.personal.verifier).await? {
        Some(secret) => Some(secret),
        None => match slot.asked(host).await? {
            Some(receiving) => adopt_delivered(host, device, &state, &slot, &receiving).await?,
            None => None,
        },
    };
    match secret {
        Some(secret) => Ok(Some(preceding(host, device, state, secret, None).await?)),
        None => Ok(None),
    }
}

pub async fn hold<H: SecretHost>(
    host: &H,
    device: &Device,
    program: &str,
    before: Option<&Keys>,
) -> Result<Custody, Error> {
    if let Some(state) = folder(host, device, program).await? {
        return hold_folder(host, device, state, before).await;
    }
    found(host, device, program).await?;
    match folder(host, device, program).await? {
        Some(state) => hold_folder(host, device, state, before).await,
        None => Ok(Custody::Founded),
    }
}

pub async fn hold_folder<H: SecretHost>(
    host: &H,
    device: &Device,
    state: State,
    before: Option<&Keys>,
) -> Result<Custody, Error> {
    if state.personal.account != device.account {
        return Err(fault("not this account's personal folder"));
    }
    let epoch = state.personal.epoch;
    let (secret, moved) = match kept(host, device, &state).await? {
        Some(secret) => (secret, false),
        None => match request(host, device, &state).await? {
            Answer::Key(secret) => (secret, false),
            Answer::Moved(secret) => (secret, true),
            Answer::Pending => return Ok(Custody::Asked(state)),
            Answer::Taken => return Ok(Custody::Taken(state)),
            Answer::Lost => return Ok(Custody::Lost(state)),
        },
    };
    if state.rotation_needed || moved {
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
    let passed = hand_over(host, device, &state, &secret).await?;
    let keys = preceding(host, device, state, secret, before).await?;
    Ok(Custody::Held(keys, passed))
}
