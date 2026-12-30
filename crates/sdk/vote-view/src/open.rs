//! The votes a network's validators have open: what each is for, who cast one, who asked for it and
//! whose answer it waits on (README).
use std::collections::{BTreeMap, BTreeSet};

use futures::future::{join_all, try_join_all};
use identity_contract::Reference;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use valset_contract::{Asked, Later, Motion, Open as Carried, PageRequest, Waiting};
use view::prelude::*;

use crate::who;

/// How many votes pass one, whether valset asks the validators' people to approve one (`Ask`), every
/// vote that is open, and those nobody voted for and everybody asked declined, which valset keeps to be
/// asked for again.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Open {
    pub needed: u64,
    pub asks: bool,
    pub votes: Vec<Vote>,
    #[serde(default)]
    pub declined: Vec<Vote>,
}

/// The motions valset counts votes for, how many pass one, and the last block they were read at: none
/// where valset is from before a vote could name one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counted {
    pub needed: u64,
    pub waiting: Vec<Waiting>,
    pub read_at: Option<u64>,
}

/// `id` is what a link to it names: the sha256 of `motion`, the bytes the votes are counted by.
/// `unasked` are the validators still to vote whose key is on no account, so nobody is asked for theirs.
/// `from` is the block one that has its votes is carried out at, where it waits for an epoch to open.
/// `answered_at` is the address of the request the reader answers it at, where theirs is waited on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vote {
    pub id: String,
    pub motion: Vec<u8>,
    pub voters: Vec<Vec<u8>>,
    #[serde(default)]
    pub from: Option<u64>,
    pub request: Option<Request>,
    #[serde(default)]
    pub unasked: Vec<Vec<u8>>,
    #[serde(default)]
    pub answered_at: Option<String>,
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

    /// Whether it has the votes it needs and seats a computer whose own word is still to come. A vote of
    /// another kind that has them and is open waits for no computer: it waits for an epoch (`from`), or valset
    /// could not carry it out.
    pub fn waits_for_its_computer(&self, needed: u64) -> bool {
        let has_its_votes = self.voters.len() as u64 >= needed;
        has_its_votes && matches!(self.read(), Some(Motion::Promote { .. }))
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

    /// Whether somebody declined it and nobody's answer is waited on any more.
    pub fn was_declined(&self) -> bool {
        let request = self.request.as_ref();
        let was_declined = request.is_some_and(|request| !request.declined.is_empty());
        was_declined && !self.is_asked()
    }

    /// A vote nobody cast and everybody turned down is over in all but name.
    fn is_open(&self) -> bool {
        !self.voters.is_empty() || !self.was_declined()
    }
}

impl Counted {
    /// Whether every one of `voices` voted for `motion`.
    pub fn has_every_vote_of(&self, voices: &[Vec<u8>], motion: &Motion) -> bool {
        let voters = self.voters(motion);
        voices.iter().all(|voice| voters.contains(voice))
    }

    /// Whether `motion` passes once `voices` have voted for it too.
    pub fn passes_with(&self, voices: &[Vec<u8>], motion: &Motion) -> bool {
        let voters = self.voters(motion).iter().chain(voices);
        let voters: BTreeSet<&Vec<u8>> = voters.collect();
        voters.len() as u64 >= self.needed
    }

    fn voters(&self, motion: &Motion) -> &[Vec<u8>] {
        let motion = abi::encode(motion);
        let mut waiting = self.waiting.iter();
        let waiting = waiting.find(|waiting| waiting.motion.bytes() == motion);
        waiting.map_or(&[], |waiting| &waiting.voters)
    }
}

pub async fn counted(host: &Host) -> Result<Counted, Error> {
    let (mut waiting, mut after) = (Vec::new(), None);
    let mut read_at = u64::MAX;
    loop {
        let page = PageRequest {
            after,
            ..PageRequest::every()
        };
        let asked = valset_contract::ask::Waiting { page };
        let Some((needed, page)) = host.query_where_known(asked).await? else {
            return ballots(host).await;
        };
        read_at = read_at.min(page.height);
        waiting.extend(page.items.iter().filter_map(|row| row.read()));
        match page.next {
            Some(next) => after = Some(next),
            None => {
                return Ok(Counted {
                    needed,
                    waiting,
                    read_at: Some(read_at),
                });
            }
        }
    }
}

/// The same of a valset from before `Waiting`, which tells every kind of vote it knows.
async fn ballots(host: &Host) -> Result<Counted, Error> {
    let (mut waiting, mut after) = (Vec::new(), None);
    loop {
        let page = PageRequest {
            after,
            ..PageRequest::every()
        };
        let (needed, page) = host.query(valset_contract::ask::Ballots { page }).await?;
        waiting.extend(page.items.into_iter().filter_map(|pending| {
            Some(Waiting {
                motion: Carried::of(&abi::decode(&abi::encode(&pending.motion)).ok()?),
                voters: pending.voters,
                from: Later(None),
            })
        }));
        match page.next {
            Some(next) => after = Some(next),
            None => {
                return Ok(Counted {
                    needed,
                    waiting,
                    read_at: None,
                });
            }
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

/// Whether valset's `Ask` finds anybody to ask here: a program keeps people's answers, and some validator's key
/// is on an account.
pub async fn asks_somebody(host: &Host) -> Result<bool, Error> {
    if host.seated(approvals_trait::NAME).await?.is_none() {
        return Ok(false);
    }
    let validators = host.query(valset_contract::ask::Validators).await?;
    let on_none = on_no_account(host, &validators).await?;
    Ok(on_none.len() < validators.len())
}

/// Those of `validators` whose key is on no account: none where identity keeps from the reader whose a key is.
async fn on_no_account(host: &Host, validators: &[Vec<u8>]) -> Result<Vec<Vec<u8>>, Error> {
    let references = validators.iter().cloned().map(Reference::Key).collect();
    let held = identity_contract::ask::Resolve { references };
    let held = match host.query_where_known(held).await {
        Err(refused) if refused.code == abi::reason::UNAUTHORIZED => None,
        answer => answer?,
    };
    let each = validators.iter().zip(held.into_iter().flatten());
    let on_none = each.filter(|(_, account)| account.is_none());
    Ok(on_none.map(|(key, _)| key.clone()).collect())
}

async fn answered_at(host: &Host, vote: &Vote, reader: Option<u64>) -> Option<String> {
    let reader = reader.filter(|_| vote.waits_on(reader))?;
    let motion = Sha256::digest(&vote.motion);
    let asked = approvals_trait::ask::Open {
        program: valset_contract::PROGRAM.to_owned(),
        key: valset_contract::request_key(&motion, reader),
    };
    let number = host.query(asked).await.ok().flatten()?;
    let keeps_it = host.seat(approvals_trait::NAME).await.ok()?;
    ducklink::path(&keeps_it, &[&number.to_string()])
}

/// Every open vote, the one with the most votes first.
pub async fn read(host: &Host, reader: Option<u64>) -> Result<Open, Error> {
    let asked = host.query_all_where_known(|page| valset_contract::ask::Asked { page });
    let (counted, asked) = futures::try_join!(counted(host), asked)?;
    let asks = asked.is_some();
    let mut votes: BTreeMap<Vec<u8>, Vote> = BTreeMap::new();
    let vote = |motion: &[u8]| Vote {
        id: id(motion),
        motion: motion.to_vec(),
        voters: Vec::new(),
        from: None,
        request: None,
        unasked: Vec::new(),
        answered_at: None,
    };
    for waiting in counted.waiting {
        let motion = waiting.motion.bytes();
        let voted = votes.entry(motion.to_vec()).or_insert_with(|| vote(motion));
        voted.voters = waiting.voters;
        voted.from = waiting.from.0;
    }
    let asked = asked.iter().flatten();
    for asked in asked.filter_map(|row| row.read()) {
        let motion = asked.motion.bytes();
        let request = request(host, &asked).await?;
        let voted = votes.entry(motion.to_vec()).or_insert_with(|| vote(motion));
        voted.request = Some(request);
    }
    let (mut votes, declined): (Vec<Vote>, Vec<Vote>) =
        votes.into_values().partition(Vote::is_open);
    votes.sort_by_key(|vote| (std::cmp::Reverse(vote.voters.len()), vote.id.clone()));
    if !votes.is_empty() {
        let validators = host.query(valset_contract::ask::Validators).await?;
        let unasked = on_no_account(host, &validators).await?;
        for vote in &mut votes {
            let left = unasked.iter().filter(|key| !vote.voters.contains(key));
            vote.unasked = left.cloned().collect();
        }
    }
    let requests = join_all(votes.iter().map(|vote| answered_at(host, vote, reader))).await;
    for (vote, request) in votes.iter_mut().zip(requests) {
        vote.answered_at = request;
    }
    Ok(Open {
        needed: counted.needed,
        asks,
        votes,
        declined,
    })
}
