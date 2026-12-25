//! What the page reads of the whole network at once: its validators and whom they answer to, what
//! each setting stands at, and every vote that waits (README).
use futures::future::try_join_all;
use schedule_view::{Protocol, Reader, Waits, known};
use valset_contract::{Limits, NextBlockTime, NextLimits, NextPreparationMemory, QueryPolicy, ask};
use view::block_clock::BlockClock;
use view::methods::ChainStatus;
use view::prelude::*;

use crate::votes::{self, Vote};
use crate::who::{self, Who};

#[derive(Clone, Debug, PartialEq)]
pub struct Network {
    pub clock: BlockClock,
    pub epoch_length: u64,
    pub protocol: Protocol,
    pub voices: Vec<Vec<u8>>,
    pub validators: Vec<Validator>,
    pub computers: u64,
    pub needed: u64,
    pub votes: Vec<Vote>,
    pub waits: Waits,
    pub values: Values,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Validator {
    pub key: Vec<u8>,
    pub who: Who,
}

/// What each setting stands at, and none where the network's valset is from before it knew it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Values {
    pub door_is_open: Option<bool>,
    pub reading: QueryPolicy,
    pub most_members: Option<u32>,
    pub block_time: Option<Moving<u64, NextBlockTime>>,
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

    pub fn opens_on(&self) -> u64 {
        let opening = self.next_epoch().unwrap_or(self.clock.height);
        self.protocol
            .in_force(opening.saturating_sub(1))
            .unwrap_or_default()
    }

    pub fn next_epoch(&self) -> Option<u64> {
        valset_contract::protocol::opening(self.clock.height, self.epoch_length)
    }

    pub fn next_block(&self) -> Option<u64> {
        let next = self.values.block_time.and_then(|time| time.next);
        let next = next.map(|next| next.from);
        let limits = self.values.limits.and_then(|limits| limits.next);
        let limits = limits.map(|limits| limits.from);
        let preparing = self.values.preparing.and_then(|memory| memory.next);
        let preparing = preparing.map(|next| next.from);
        let begins = self.protocol.latest().map(|latest| latest.from);
        let coming = [next, limits, preparing, begins].into_iter().flatten();
        coming.filter(|at| *at > self.clock.height).min()
    }

    pub fn vote(&self, id: &str) -> Option<&Vote> {
        self.votes.iter().find(|vote| vote.id == id)
    }

    pub fn who(&self, key: &[u8]) -> Option<&Who> {
        let mut validators = self.validators.iter();
        let validator = validators.find(|validator| validator.key == key)?;
        Some(&validator.who)
    }
}

async fn validator(host: &Host, key: Vec<u8>) -> Result<Validator, Error> {
    Ok(Validator {
        who: who::read(host, &key).await?,
        key,
    })
}

async fn validators(host: &Host) -> Result<Vec<Validator>, Error> {
    let keys = host.query(ask::Validators).await?;
    try_join_all(keys.into_iter().map(|key| validator(host, key))).await
}

struct Open {
    needed: u64,
    votes: Vec<Vote>,
    waits: Waits,
}

async fn open(host: &Host) -> Result<Open, Error> {
    let open = schedule_view::motions(host).await?;
    Ok(Open {
        needed: open.needed,
        votes: votes::read(host, open.waiting).await?,
        waits: open.waits,
    })
}

async fn values(host: &Host, block_ms: u64) -> Result<Values, Error> {
    let block_time = host.query(ask::BlockTime);
    let limits = host.query(ask::Limits);
    let preparing = host.query(ask::PreparationMemory);
    let door = host.query(ask::Door);
    let reading = host.query(ask::QueryPolicy);
    let most_members = host.query(ask::MemberCap);
    let block_time = known(block_time.await)?;
    let limits = known(limits.await)?;
    let preparing = known(preparing.await)?;
    Ok(Values {
        door_is_open: known(door.await)?.map(|(open,)| open),
        reading: reading.await?,
        most_members: known(most_members.await)?.map(|(members,)| members),
        block_time: block_time.map(|(now, next)| Moving {
            now: now.unwrap_or(block_ms),
            next,
        }),
        limits: limits.map(|(now, next)| Moving { now, next }),
        preparing: preparing.map(|(now, next)| Moving { now, next }),
    })
}

pub async fn read(host: Host, reader: Reader) -> Result<Network, Error> {
    let (network, clock) =
        futures::try_join!(host.ask::<ChainStatus>(()), BlockClock::read(&host))?;
    let (validators, members, open, protocol, voices, values) = futures::try_join!(
        validators(&host),
        host.query(ask::Members),
        open(&host),
        schedule_view::protocol(&host),
        schedule_view::voices(&host, &reader),
        values(&host, network.block_time_ms),
    )?;
    Ok(Network {
        clock,
        epoch_length: network.epoch_length,
        protocol,
        voices,
        validators,
        computers: members.len() as u64,
        needed: open.needed,
        votes: open.votes,
        waits: open.waits,
        values,
    })
}
