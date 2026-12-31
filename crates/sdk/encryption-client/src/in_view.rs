//! The code of encryption in an app as the client: the app signs its ops with nobody looking and brings what
//! is sealed to the account to the program at the role `mls`. A pass that no node answered is run again as
//! one does.
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::pin::pin;

use encryption_contract::{Op, PROGRAM, Resource};
use encryption_role::Until;
use error::Error;
use futures::future::{Either, select, select_all};
use mls_keys::{Asked, Hosted, Keys as _, is_unknown};
use mls_role::{AccountNumber, Answer, Ask, ROLE};
use view::host::{Ended, unanswered};
use view::methods::{AskDevice, DeviceAsk, SignForProgram, WaitDevice, decode, encode, refusal};
use view::{AskAgain, Host};

use crate::{Client, Newest, Opener, Usable};

fn asked(ask: &Ask) -> DeviceAsk {
    DeviceAsk {
        to: ROLE.to_owned(),
        body: encode(ask),
    }
}

fn read(answer: &[u8]) -> Result<Answer, Error> {
    decode(answer).map_err(view::host::malformed)
}

fn untold() -> Error {
    let why = "nothing says any more whether this account's key is here";
    Error::new(refusal::REQUEST_CLOSED, why)
}

impl Client for Host {
    async fn query<A: program::Ask + 'static>(&self, ask: A) -> Result<A::Reply, Error> {
        Host::query(self, ask).await
    }

    async fn send(&self, op: Op) -> Result<(), Error> {
        let host = self.unfelt();
        let sent = host.ask::<SignForProgram>(encode(&op)).await;
        let cut_short = |why: &str| Err(Error::new(refusal::REQUEST_CLOSED, why));
        match host.ended(PROGRAM, sent).await {
            Ended::Applied(_) => Ok(()),
            Ended::Refused(refusal) | Ended::Unsent(refusal) => Err(refusal),
            Ended::Lost => cut_short("no block took what this device sent"),
            Ended::Unknown => cut_short("no answer came back to what this device sent"),
        }
    }

    async fn open(&self, version: u32, label: Vec<u8>, sealed: Vec<u8>) -> Result<Answer, Error> {
        let ask = Ask::Open {
            version,
            label,
            sealed,
        };
        read(&self.ask::<AskDevice>(asked(&ask)).await?)
    }

    async fn random32(&self) -> Result<[u8; 32], Error> {
        mls_keys::Store::random32(self).await
    }

    fn log(&self, line: &str) {
        Host::log(self, line);
    }
}

pub async fn waits(opener: &Opener<Host>, thing: &Resource, until: Until) -> Result<u32, Error> {
    let came = comes_or_not(opener, thing, until, |version| Ask::Wait { version });
    came.await?.ok_or_else(untold)
}

/// Whether a text under `version` opens on this device, once that is settled ([`encryption_role::Ask`]).
pub async fn comes(opener: &Opener<Host>, thing: &Resource, version: u32) -> Result<bool, Error> {
    let until = Until::Opens { version };
    let came = comes_or_not(opener, thing, until, |version| Ask::Comes { version });
    Ok(came.await?.is_some())
}

/// The version that did what is waited for. None where this device goes without: only what asks for the
/// account's own keys by [`Ask::Comes`] is told so.
async fn comes_or_not(
    opener: &Opener<Host>,
    thing: &Resource,
    until: Until,
    asks: fn(u32) -> Ask,
) -> Result<Option<u32>, Error> {
    let host = opener.client();
    let goes_without = matches!(asks(0), Ask::Comes { .. });
    let moves = async |from: &Usable| {
        let changed = async || {
            let now = opener.came(thing, until).await?;
            Ok((now != *from).then_some(now))
        };
        let moved = host.landed_by(PROGRAM, u64::MAX, changed).await?;
        Ok::<_, Error>(moved.unwrap_or_else(|| from.clone()))
    };
    let mut now = Usable::Later;
    loop {
        now = match &now {
            Usable::Now(version) => return Ok(Some(*version)),
            Usable::Broken if goes_without => return Ok(None),
            Usable::Later | Usable::Broken => moves(&now).await?,
            Usable::With(lacked) => {
                let key = pin!(one_comes(host, lacked, asks));
                let moved = pin!(moves(&now));
                match select(key, moved).await {
                    Either::Right((moved, _)) => moved?,
                    Either::Left((is_here, _)) => match is_here? {
                        true => opener.came(thing, until).await?,
                        false => return Ok(None),
                    },
                }
            }
        };
    }
}

/// Whether one of these versions of the account's own key is here, once it is or none of them comes.
async fn one_comes(
    host: &Host,
    versions: &BTreeSet<u32>,
    asks: fn(u32) -> Ask,
) -> Result<bool, Error> {
    let wait = |version: &u32| Box::pin(host.ask::<WaitDevice>(asked(&asks(*version))));
    let mut waits: Vec<_> = versions.iter().map(wait).collect();
    while !waits.is_empty() {
        let (told, _, others) = select_all(waits).await;
        match read(&told?)? {
            Answer::Ready => return Ok(true),
            Answer::Gone => waits = others,
            Answer::Waiting | Answer::Broken | Answer::Plain(_) => return Err(untold()),
        }
    }
    Ok(false)
}

pub async fn has_one_of(host: &Host, versions: &BTreeSet<u32>) -> Result<(), Error> {
    if versions.is_empty() {
        return std::future::pending().await;
    }
    let is_here = one_comes(host, versions, |version| Ask::Wait { version }).await?;
    is_here.then_some(()).ok_or_else(untold)
}

/// Where the app keeps the newest keys for the notices that come while it is closed.
pub struct Lender {
    keys: Asked<Hosted>,
    lent: RefCell<Option<Vec<u8>>>,
}

impl Lender {
    pub async fn of(host: &Host) -> Result<Self, Error> {
        Ok(Lender {
            keys: Asked(Hosted::open(host, PROGRAM).await?),
            lent: RefCell::default(),
        })
    }

    async fn lend(&self, newest: &Newest) -> Result<(), Error> {
        let keys = encode(&newest.lent);
        if self.lent.borrow().as_ref() == Some(&keys) {
            return Ok(());
        }
        match self.keys.lend_keys(Some(keys.clone())).await {
            Err(refused) if !is_unknown(&refused) => return Err(refused),
            Ok(()) | Err(_) => {}
        }
        *self.lent.borrow_mut() = Some(keys);
        Ok(())
    }
}

pub async fn keeps_up(
    opener: &Opener<Host>,
    lender: &Lender,
    me: AccountNumber,
) -> Result<BTreeSet<u32>, Error> {
    let mut again = None;
    loop {
        let ended = pass(opener, lender, me).await;
        let is_due = ended.as_ref().is_err_and(unanswered);
        if !is_due {
            return ended;
        }
        let again = again.get_or_insert_with(|| AskAgain::new(opener.client().clone()));
        if !again.due().await {
            return ended;
        }
    }
}

async fn pass(
    opener: &Opener<Host>,
    lender: &Lender,
    me: AccountNumber,
) -> Result<BTreeSet<u32>, Error> {
    let newest = opener.newest().await?;
    if let Err(refused) = lender.lend(&newest).await {
        let what = "the keys for notices were not lent";
        opener
            .client()
            .log(format!("encryption: {what}: {refused}"));
    }
    let unpaid = opener.pay(me).await?;
    match newest.unsaid.into_iter().chain(unpaid).find(unanswered) {
        Some(refused) => Err(refused),
        None => Ok(newest.lacks),
    }
}
