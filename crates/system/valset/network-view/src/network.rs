//! What both screens read of the whole network at once: its validators and whom they answer to, what
//! each setting stands at, and every vote that is open (README).
use schedule_view::{ByThen, Reader, Rules};
use valset_contract::{
    Limits, Motion, NextBlockTime, NextLimits, NextPreparationMemory, QueryPolicy, ask,
};
use view::block_clock::BlockClock;
use view::methods::ChainStatus;
use view::prelude::*;
use vote_view::voters::{self, Voters};
use vote_view::who::{self, Who};

use crate::passed::{self, Passed};
use crate::votes::{self, Vote};

#[derive(Clone, Debug, PartialEq)]
pub struct Network {
    pub clock: BlockClock,
    pub epoch_length: u64,
    pub rules: Rules,
    pub voices: Vec<Vec<u8>>,
    pub validators: Vec<Validator>,
    /// Whom a vote started here asks.
    pub voters: Voters,
    pub computers: u64,
    pub needed: u64,
    pub votes: Vec<Vote>,
    /// The picked vote, where it is open no more and passed.
    pub passed: Option<Passed>,
    pub values: Values,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Validator {
    pub key: Vec<u8>,
    pub who: Who,
    /// Whose vote is its, none where nobody can be asked for it or the reader may not know.
    pub votes: Option<u64>,
}

/// What each setting stands at, and none where the network's valset is from before it knew it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Values {
    pub door_is_open: Option<bool>,
    pub reading: QueryPolicy,
    pub most_members: Option<u32>,
    pub block_time: Option<Moving<Option<u64>, NextBlockTime>>,
    pub limits: Option<Moving<Option<Limits>, NextLimits>>,
    pub preparing: Option<Moving<u64, NextPreparationMemory>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moving<Now, Next> {
    pub now: Now,
    pub next: Option<Next>,
}

impl Network {
    pub fn votes_here(&self) -> bool {
        !self.voices.is_empty()
    }

    pub fn is_the_readers(&self) -> bool {
        let is_theirs = |validator: &Validator| self.voices.contains(&validator.key);
        self.votes_here() && self.validators.iter().all(is_theirs)
    }

    /// Whether a vote the reader starts passes as it is asked for.
    pub fn passes_at_once(&self) -> bool {
        self.voters.pass_at_once(self.needed)
    }

    pub fn answers_its_own_alone(&self) -> bool {
        self.values.reading == QueryPolicy::Closed
    }

    pub fn rules_as_the_epoch_closes(&self) -> ByThen {
        let opening = self.next_epoch().unwrap_or(self.clock.height);
        self.rules.by(opening.saturating_sub(1))
    }

    pub fn next_epoch(&self) -> Option<u64> {
        valset_contract::protocol::opening(self.clock.height, self.epoch_length)
    }

    /// The blocks what is decided takes effect in, each said as a time.
    pub fn blocks_to_come(&self) -> impl Iterator<Item = u64> {
        let next = self.values.block_time.and_then(|time| time.next);
        let next = next.map(|next| next.from);
        let limits = self.values.limits.and_then(|limits| limits.next);
        let limits = limits.map(|limits| limits.from);
        let preparing = self.values.preparing.and_then(|memory| memory.next);
        let preparing = preparing.map(|next| next.from);
        let begins = self.rules.next_begin();
        [next, limits, preparing, begins].into_iter().flatten()
    }

    pub fn vote(&self, id: &str) -> Option<&Vote> {
        self.votes.iter().find(|vote| vote.open.id == id)
    }

    pub fn passed(&self, id: &str) -> Option<&Passed> {
        let passed = self.passed.as_ref();
        passed.filter(|passed| passed.vote.open.id == id)
    }

    /// Whether a vote for exactly this is open.
    pub fn is_open(&self, motion: &Motion) -> bool {
        self.vote(&vote_view::open::id(&abi::encode(motion)))
            .is_some()
    }

    /// Who voted for it first, for a vote nobody was asked to approve.
    pub fn started(&self, vote: &Vote) -> Option<&Who> {
        let first = vote.open.voters.first()?;
        let mut validators = self.validators.iter();
        let validator = validators.find(|validator| validator.key == *first)?;
        Some(&validator.who)
    }
}

async fn validators(host: &Host, reader: Option<u64>) -> Result<(Vec<Validator>, Voters), Error> {
    let keys = host.query(ask::Validators);
    let (keys, votes) = futures::try_join!(keys, voters::each(host))?;
    let votes = votes.unwrap_or_default();
    let who = who::read_all(host, &keys);
    let voters = Voters::among(host, &votes, reader);
    let (who, voters) = futures::try_join!(who, voters)?;
    let read = keys.into_iter().zip(who).map(|(key, who)| {
        let voter = votes.iter().find(|voter| voter.key == key);
        let votes = voter.and_then(|voter| voter.votes);
        Validator { key, who, votes }
    });
    let mut validators: Vec<Validator> = read.collect();
    validators.sort_by_cached_key(|validator| {
        let who = &validator.who;
        (
            who.person().to_owned(),
            who.name.clone(),
            validator.key.clone(),
        )
    });
    Ok((validators, voters))
}

async fn values(host: &Host) -> Result<Values, Error> {
    let block_time = host.query_where_known(ask::BlockTime);
    let limits = host.query_where_known(ask::Limits);
    let preparing = host.query_where_known(ask::PreparationMemory);
    let door = host.query_where_known(ask::Door);
    let reading = host.query(ask::QueryPolicy);
    let most_members = host.query_where_known(ask::MemberCap);
    let block_time = block_time.await?;
    let limits = limits.await?;
    let preparing = preparing.await?;
    Ok(Values {
        door_is_open: door.await?.map(|(open,)| open),
        reading: reading.await?,
        most_members: most_members.await?.map(|(members,)| members),
        block_time: block_time.map(|(now, next)| Moving { now, next }),
        limits: limits.map(|(now, next)| Moving { now, next }),
        preparing: preparing.map(|(now, next)| Moving { now, next }),
    })
}

pub async fn read(host: Host, reader: Reader, picked: Option<String>) -> Result<Network, Error> {
    let (network, rules, validators, members, open, voices, values) = futures::try_join!(
        host.ask::<ChainStatus>(()),
        schedule_view::rules(&host),
        validators(&host, reader.account),
        host.query(ask::Members),
        votes::read(&host, reader.account),
        schedule_view::voices(&host, &reader),
        values(&host),
    )?;
    let (validators, voters) = validators;
    let (needed, mut votes) = open;
    votes.sort_by_key(|vote| !vote.open.waits_on(reader.account));
    let is_open = |id: &String| votes.iter().any(|vote| vote.open.id == *id);
    let passed = match picked.filter(|id| !is_open(id)) {
        Some(id) => passed::read(&host, &id).await?,
        None => None,
    };
    Ok(Network {
        clock: rules.clock(),
        epoch_length: network.epoch_length,
        rules,
        voices,
        validators,
        voters,
        computers: members.len() as u64,
        needed,
        votes,
        passed,
        values,
    })
}
