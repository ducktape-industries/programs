//! The person this device acts for: their account by the wallet key, and the key's place among the
//! account's devices, which each program keeps one device in for each key. An agent on a key of its
//! own opens the secrets it was let read the same way, and has its account's key, and nothing else that
//! is encrypted.
use std::rc::Rc;

use encryption_client::Opener;
use error::Error;
use files_sealed::Reader;
use identity_contract::{Being, Face, Kind, ask};
use mls_view::{Entry, Held, Program, entry};

use crate::hand::{ByHand, Hand, InKey, InMail, InRooms, InSecrets, OpensByKey, asked};
use crate::net::Net;
use crate::shelf::Shelf;
use crate::stop::Stop;

pub struct Person<N: Net> {
    pub hand: Hand<N>,
    pub mail: Hand<N>,
    pub for_secrets: Hand<N>,
    pub for_key: Hand<N>,
    pub account: u64,
    pub is_agent: bool,
    pub rooms: chat_sealed::Slot<ByHand<N, InRooms>>,
    pub mailboxes: email_sealed::Slot<ByHand<N, InMail>>,
    pub secrets: secrets_sealed::Slot<InSecrets<N>>,
    pub key: mls_client::Slot<InKey<N>>,
    pub encryption: Opener<OpensByKey<N>>,
    pub folders: Reader<Hand<N>>,
    /// Whether the person wants this device in the place another of the same key holds.
    pub takes_over: Box<dyn Fn() -> bool>,
}

impl<N: Net> Person<N> {
    /// `shelf` opens what this device keeps for the account the key is on: a key can leave one account
    /// and join another, whose uploads and device groups are counted from their own start.
    pub async fn of(
        net: N,
        shelf: impl FnOnce(u64) -> Result<Shelf, Error>,
        takes_over: Box<dyn Fn() -> bool>,
    ) -> Result<Self, Stop> {
        let person = Self::or_agent(net, shelf, takes_over).await?;
        match person.is_agent {
            true => Err(Stop::NotAPerson(person.account)),
            false => Ok(person),
        }
    }

    pub async fn or_agent(
        net: N,
        shelf: impl FnOnce(u64) -> Result<Shelf, Error>,
        takes_over: Box<dyn Fn() -> bool>,
    ) -> Result<Self, Stop> {
        let key = net.signer().public_key();
        let account = asked(&net, ask::OfKey { key: key.clone() }).await?;
        let account = account.ok_or(Stop::OnNoAccount)?;
        let is_agent = match kind_of(&net, account).await?.being() {
            Some(Being::Person) => false,
            Some(Being::Agent { .. }) => true,
            _ => return Err(Stop::NotAPerson(account)),
        };
        let hand = Hand::of(net, shelf(account)?, key.clone());
        let folders = Reader {
            personal: Default::default(),
            chain: hand.shelf.chain().to_owned(),
            slot: Default::default(),
            me: account,
            signer: key,
        };
        let slot = mls_client::Slot::default();
        let opens = OpensByKey {
            hand: hand.for_key(),
            key: Rc::clone(&slot),
            me: account,
        };
        Ok(Self {
            encryption: Opener::new(opens, hand.shelf.chain()),
            mail: hand.for_mail(),
            for_secrets: hand.for_secrets(),
            for_key: hand.for_key(),
            hand,
            account,
            is_agent,
            rooms: Default::default(),
            mailboxes: Default::default(),
            secrets: Default::default(),
            key: slot,
            folders,
            takes_over,
        })
    }

    /// Stops before this device would put another app's keys out: one key has one device in each
    /// program, and what another app on it holds would open nothing new any more.
    pub async fn takes_its_place<G>(&self, hand: &Hand<N>, held: &Held<G>) -> Result<(), Stop>
    where
        G: Program<Host = Hand<N>>,
    {
        let is_anothers = entry(hand, held, &hand.key).await? == Entry::AnotherApps;
        match is_anothers && !(self.takes_over)() {
            true => Err(Stop::PlaceHeld),
            false => Ok(()),
        }
    }
}

pub async fn only_a_person(net: &impl Net, account: u64) -> Result<(), Stop> {
    match kind_of(net, account).await? {
        Kind::User => Ok(()),
        _ => Err(Stop::NotAPerson(account)),
    }
}

async fn kind_of(net: &impl Net, account: u64) -> Result<Kind, Stop> {
    Ok(face_of(net, account).await?.ok_or(Stop::Newer)?.kind)
}

pub async fn face_of(net: &impl Net, account: u64) -> Result<Option<Face>, Stop> {
    let accounts = vec![account];
    let faces = asked(net, ask::Faces { accounts }).await?;
    let face = faces.into_iter().flatten().next();
    Ok(face.ok_or(Stop::NoSuchAccount(account))?.read())
}
