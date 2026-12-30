//! The votes a network's validators have open: what each is for, who cast one, who asked for it and
//! whose answer it waits on (README).
use std::collections::BTreeSet;

use abi::open::Later;
use futures::future::join_all;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use validators_role::{Motion, OBJECT, PageRequest, Part, VoteStands, Waiting, WhichVotes, ask};
use view::accounts::{Names, named};
use view::prelude::*;

use crate::{ui, voters, who};

/// How many votes pass one, whether people can be asked for their votes here, every vote that is open, and
/// those nobody voted for and everybody asked declined, which are kept to be asked for again.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Open {
    pub needed: u64,
    pub asks: bool,
    pub votes: Vec<Vote>,
    #[serde(default)]
    pub declined: Vec<Vote>,
}

/// The motions that have a vote, how many pass one, and the last block they were read at.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counted {
    pub needed: u64,
    pub waiting: Vec<Waiting>,
    pub read_at: u64,
}

/// `id` is what a link to it names: the sha256 of `motion`, the bytes the votes are counted by.
/// `unasked` are the validators still to vote whose key is on no account, so nobody is asked for theirs.
/// `from` is the block one that has its votes is carried out at, where it waits for an epoch to open.
/// `answered_at` is the address of the request the reader answers it at, where theirs is waited on, `page`
/// that of its own page, and `nodes` that of where somebody takes the votes of `unasked` on.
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
    #[serde(default)]
    pub page: Option<String>,
    #[serde(default)]
    pub nodes: Option<String>,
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

impl Person {
    pub(crate) fn of(names: &Names, account: u64) -> Person {
        let name = who::called(names, account);
        Person { account, name }
    }
}

pub fn id(motion: &[u8]) -> String {
    abi::hex(&Sha256::digest(motion))
}

/// The op the program of a role is sent, as a part that stands by itself.
pub fn of_a_role(role: &str, op: Vec<u8>) -> Part {
    Part::Role {
        role: role.to_owned(),
        op,
        with: Vec::new(),
    }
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
    /// another kind that has them and is open waits for no computer: it waits for an epoch (`from`), or it
    /// could not be carried out.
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

/// How many votes pass one, the last block the open ones were read at, and those.
#[derive(Default)]
struct Standing {
    needed: u64,
    read_at: u64,
    votes: Vec<VoteStands>,
}

/// None where the program that fills the validators' role takes no votes.
async fn standing(host: &Host) -> Result<Option<Standing>, Error> {
    let (mut votes, mut after) = (Vec::new(), None);
    let mut read_at = u64::MAX;
    loop {
        let page = PageRequest {
            after,
            ..PageRequest::every()
        };
        let of = WhichVotes::Open;
        let found = host.query_where_offered(ask::Votes { of, page }).await?;
        let Some((needed, page)) = found else {
            return Ok(None);
        };
        read_at = read_at.min(page.height);
        votes.extend(page.items.iter().filter_map(|row| row.read()));
        match page.next {
            Some(next) => after = Some(next),
            None => {
                return Ok(Some(Standing {
                    needed,
                    read_at,
                    votes,
                }));
            }
        }
    }
}

pub async fn counted(host: &Host) -> Result<Counted, Error> {
    let Standing {
        needed,
        read_at,
        votes,
    } = standing(host).await?.unwrap_or_default();
    let voted = votes.into_iter().filter(|vote| !vote.voters.is_empty());
    let waiting = voted.filter_map(|vote| {
        Some(Waiting {
            motion: vote.motion?,
            voters: vote.voters,
            from: Later(vote.from),
        })
    });
    Ok(Counted {
        needed,
        waiting: waiting.collect(),
        read_at,
    })
}

fn request(names: &Names, asked: validators_role::Request) -> Request {
    let people = |accounts: Vec<u64>| {
        let people = accounts
            .into_iter()
            .map(|account| Person::of(names, account));
        people.collect()
    };
    Request {
        by: Person::of(names, asked.by),
        note: asked.note,
        waits_on: people(asked.waits_on),
        declined: people(asked.declined),
    }
}

/// Whether an ask for votes finds anybody to ask here: a program keeps people's answers, and somebody votes for
/// a validator.
pub async fn asks_somebody(host: &Host) -> Result<bool, Error> {
    if host.seated(approvals_trait::NAME).await?.is_none() {
        return Ok(false);
    }
    let voters = voters::each(host).await?;
    Ok(voters.is_none_or(|voters| voters.iter().any(|voter| voter.votes.is_some())))
}

/// The validators whose key is on no account: none where the reader may not know whose a key is.
async fn on_no_account(host: &Host) -> Result<Vec<Vec<u8>>, Error> {
    let voters = voters::each(host).await?.unwrap_or_default();
    let on_none = voters.into_iter().filter(|voter| voter.computer.is_none());
    Ok(on_none.map(|voter| voter.key).collect())
}

/// Where somebody takes the votes of `unasked` on: the page of the one there is, else of every computer.
fn takes_votes_on(computers: &str, unasked: &[Vec<u8>]) -> Option<String> {
    match unasked {
        [] => None,
        [one] => ducklink::path(computers, &[ui::COMPUTER, &abi::hex(one)]),
        _ => ducklink::path(computers, &[]),
    }
}

/// `counts` is the program that counts the votes and asked for the reader's.
async fn answered_at(
    host: &Host,
    counts: &str,
    vote: &Vote,
    reader: Option<u64>,
) -> Option<String> {
    let reader = reader.filter(|_| vote.waits_on(reader))?;
    let motion = Sha256::digest(&vote.motion);
    let asked = approvals_trait::ask::Open {
        program: counts.to_owned(),
        key: validators_role::request_key(&motion, reader),
    };
    let number = host.query(asked).await.ok().flatten()?;
    let keeps_it = host.seat(approvals_trait::NAME).await.ok()?;
    ducklink::path(&keeps_it, &[&number.to_string()])
}

/// Every open vote, the one with the most votes first.
pub async fn read(host: &Host, reader: Option<u64>) -> Result<Open, Error> {
    let standing = standing(host).await?;
    let asks = standing.is_some();
    let Standing { needed, votes, .. } = standing.unwrap_or_default();
    let asked = votes.iter().filter_map(|vote| vote.asked.as_ref());
    let people = asked.flat_map(|asked| {
        let answers = asked.waits_on.iter().chain(&asked.declined);
        answers.copied().chain([asked.by])
    });
    let names = named(host, people).await?;
    let counts = host.seated(abi::role::VALIDATORS).await?;
    let counts = counts.unwrap_or_default();
    let votes = votes.into_iter().filter_map(|vote| {
        let motion = vote.motion?.bytes().to_vec();
        Some(Vote {
            id: abi::hex(&vote.id),
            motion,
            voters: vote.voters,
            from: vote.from,
            request: vote.asked.map(|asked| request(&names, asked)),
            unasked: Vec::new(),
            answered_at: None,
            page: ducklink::path(&counts, &[OBJECT, &abi::hex(&vote.id)]),
            nodes: None,
        })
    });
    let (mut votes, declined): (Vec<Vote>, Vec<Vote>) = votes.partition(Vote::is_open);
    votes.sort_by_key(|vote| (std::cmp::Reverse(vote.voters.len()), vote.id.clone()));
    if !votes.is_empty() {
        let unasked = on_no_account(host).await?;
        let computers = host.seated(abi::role::HALO).await?;
        for vote in &mut votes {
            let left = unasked.iter().filter(|key| !vote.voters.contains(key));
            vote.unasked = left.cloned().collect();
            let computers = computers.as_ref();
            vote.nodes = computers.and_then(|computers| takes_votes_on(computers, &vote.unasked));
        }
    }
    let requests = votes.iter();
    let requests = requests.map(|vote| answered_at(host, &counts, vote, reader));
    let requests = join_all(requests).await;
    for (vote, request) in votes.iter_mut().zip(requests) {
        vote.answered_at = request;
    }
    Ok(Open {
        needed,
        asks,
        votes,
        declined,
    })
}
