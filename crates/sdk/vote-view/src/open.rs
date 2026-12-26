//! The votes a network's validators have open: what each is for, who cast one, who asked for it and
//! whose answer it waits on (README).
use std::collections::BTreeMap;

use futures::future::try_join_all;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use valset_contract::{Asked, Motion, PageRequest, Waiting};
use view::prelude::*;

use crate::who;

/// How many votes pass one, and every vote that is open.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Open {
    pub needed: u64,
    pub votes: Vec<Vote>,
}

/// `id` is what a link to it names: the sha256 of `motion`, the bytes the votes are counted by.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vote {
    pub id: String,
    pub motion: Vec<u8>,
    pub voters: Vec<Vec<u8>>,
    pub request: Option<Request>,
}

/// Who asked the validators' people to approve it, what they said it brings, and how each answered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    pub by: Person,
    pub note: String,
    pub waits_on: Vec<Person>,
    pub declined: Vec<Person>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub account: u64,
    pub name: String,
}

pub fn id(motion: &[u8]) -> String {
    abi::hex(&Sha256::digest(motion))
}

/// Each motion that `motion` carries out: itself, or one for each part.
pub fn motions(motion: &Motion) -> Vec<Motion> {
    match motion {
        Motion::Together(parts) => parts.iter().map(|part| part.motion()).collect(),
        motion => vec![motion.clone()],
    }
}

impl Vote {
    /// None where the motion is of a kind this view was built before.
    pub fn read(&self) -> Option<Motion> {
        abi::decode(&self.motion).ok()
    }

    /// Each motion it carries out, none where this view cannot read it.
    pub fn motions(&self) -> Vec<Motion> {
        self.read().as_ref().map(motions).unwrap_or_default()
    }

    pub fn has_every_vote_of(&self, voices: &[Vec<u8>]) -> bool {
        voices.iter().all(|voice| self.voters.contains(voice))
    }

    pub fn has_a_vote_of(&self, voices: &[Vec<u8>]) -> bool {
        voices.iter().any(|voice| self.voters.contains(voice))
    }

    pub fn waits_on(&self, account: Option<u64>) -> bool {
        let mut people = self.request.iter().flat_map(|request| &request.waits_on);
        people.any(|person| Some(person.account) == account)
    }

    /// Whether somebody's answer is still waited on.
    pub fn is_asked(&self) -> bool {
        let request = self.request.as_ref();
        request.is_some_and(|request| !request.waits_on.is_empty())
    }

    /// A vote nobody cast and everybody turned down is over in all but name.
    fn is_open(&self) -> bool {
        let request = self.request.as_ref();
        let was_declined = request.is_some_and(|request| !request.declined.is_empty());
        !self.voters.is_empty() || self.is_asked() || !was_declined
    }
}

async fn waiting(host: &Host) -> Result<(u64, Vec<Waiting>), Error> {
    let (mut waiting, mut after) = (Vec::new(), None);
    loop {
        let page = PageRequest {
            after,
            ..PageRequest::every()
        };
        let (needed, page) = host.query(valset_contract::ask::Waiting { page }).await?;
        waiting.extend(page.items.iter().filter_map(|row| row.read()));
        match page.next {
            Some(next) => after = Some(next),
            None => return Ok((needed, waiting)),
        }
    }
}

async fn person(host: &Host, account: u64) -> Result<Person, Error> {
    let name = who::name(host, account).await?;
    Ok(Person { account, name })
}

async fn people(host: &Host, accounts: &[u64]) -> Result<Vec<Person>, Error> {
    try_join_all(accounts.iter().map(|account| person(host, *account))).await
}

async fn request(host: &Host, asked: &Asked) -> Result<Request, Error> {
    Ok(Request {
        by: person(host, asked.by).await?,
        note: asked.note.clone(),
        waits_on: people(host, &asked.waits_on).await?,
        declined: people(host, &asked.declined).await?,
    })
}

/// Every open vote, the one with the most votes first.
pub async fn read(host: &Host) -> Result<Open, Error> {
    let asked = host.query_all(|page| valset_contract::ask::Asked { page });
    let ((needed, waiting), asked) = futures::try_join!(waiting(host), asked)?;
    let mut votes: BTreeMap<Vec<u8>, Vote> = BTreeMap::new();
    let vote = |motion: &[u8]| Vote {
        id: id(motion),
        motion: motion.to_vec(),
        voters: Vec::new(),
        request: None,
    };
    for waiting in waiting {
        let motion = waiting.motion.bytes();
        let voted = votes.entry(motion.to_vec()).or_insert_with(|| vote(motion));
        voted.voters = waiting.voters;
    }
    for asked in asked.iter().filter_map(|row| row.read()) {
        let motion = asked.motion.bytes();
        let request = request(host, &asked).await?;
        let voted = votes.entry(motion.to_vec()).or_insert_with(|| vote(motion));
        voted.request = Some(request);
    }
    let mut votes: Vec<Vote> = votes.into_values().filter(Vote::is_open).collect();
    votes.sort_by_key(|vote| (std::cmp::Reverse(vote.voters.len()), vote.id.clone()));
    Ok(Open { needed, votes })
}
