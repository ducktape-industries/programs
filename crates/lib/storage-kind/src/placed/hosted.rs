//! The placement's seat over the host's calls: its row and blobs' answers as the network has them,
//! bodies the network gives, ops landed, a lane's ask, and one run at a time where that is due.
use std::marker::PhantomData;
use std::rc::Rc;

use abi::kernel::validators::QueryPolicy;
use abi::open::{self, Open};
use abi::role::halo::{
    BLOBS_READ, BlobsRead, HOLD, LAND, LANE, LOCK, LaneAsk, Lock, LockAsk, PLACEMENT, Placement,
    QUERY, QUERY_AT, QueryAsk, QueryAt, SECRETS, SecretAsk, StreamId,
};
use abi::stowed::Stowed;
use abi::{BLOCK_BYTES, Blob, BlobId};
use blob::contract::storage::{Answer, Ask, Kept as Custody, Label, Standing};
use blob::contract::{Query, Reply};
use borsh::{BorshDeserialize, BorshSerialize};
use program::{Ctx, Error, closed, decoded, invalid, unexpected_reply};
use storage_words::{Op, Setting};

use super::asked::answered;
use super::standing::says;
use super::{Kind, Seat};
use crate::chain::{Kept, PLACES};

#[cfg(test)]
mod tests;

const LOADED: &str = "loaded";
const NEXT: &str = "next";
const SPEAKS: &str = "speaks";

pub(crate) struct Hosted<K> {
    ctx: Rc<Ctx>,
    node: Vec<u8>,
    kind: PhantomData<K>,
}

async fn called<T: BorshDeserialize>(
    ctx: &Ctx,
    target: &str,
    ask: &impl BorshSerialize,
    shape: &str,
) -> Result<T, Error> {
    let answer = ctx.call_raw(target, abi::encode(ask)).await?;
    decoded(target, shape, &answer)
}

fn known(stowed: Option<Open<Stowed>>) -> Result<Option<Stowed>, Error> {
    let read = |stowed: Open<Stowed>| {
        let known = stowed.read();
        known.ok_or_else(|| unexpected_reply("blobs", "Stowed", &stowed))
    };
    stowed.map(read).transpose()
}

impl<K: Kind> Hosted<K> {
    pub(crate) async fn new(ctx: Ctx) -> Result<Self, Error> {
        let answer = ctx.call_raw(PLACEMENT, Vec::new()).await?;
        let placement: Placement = decoded(PLACEMENT, "Placement", &answer)?;
        let kind = PhantomData;
        let (ctx, node) = (Rc::new(ctx), placement.node);
        Ok(Hosted { ctx, node, kind })
    }

    pub(crate) fn ctx(&self) -> &Ctx {
        &self.ctx
    }

    /// Whether this run is the one that tries the place next: not while another waits, which reads
    /// all this one would. One of a placement that just loaded waits beside it, as it tries any.
    pub(crate) async fn next(&self, loaded: bool) -> Result<bool, Error> {
        let waits = if loaded { LOADED } else { NEXT };
        if !self.takes(waits).await? {
            return Ok(false);
        }
        self.alone().await?;
        let name = waits.as_bytes().to_vec();
        let release = abi::encode(&LockAsk::Release { name });
        self.ctx.call_raw(LOCK, release).await?;
        Ok(true)
    }

    /// Whether this run took the lock, which it has until it gives it back or ends.
    async fn takes(&self, name: &str) -> Result<bool, Error> {
        let name = name.as_bytes().to_vec();
        let lock: Lock = called(&self.ctx, LOCK, &LockAsk::Take { name }, "Lock").await?;
        Ok(lock == Lock::Taken)
    }

    fn blobs(&self) -> Result<String, Error> {
        Ok(self.ctx.env().role(abi::role::BLOBS)?.clone())
    }

    async fn validators(&self, read: &closed::Read) -> Result<closed::Reply, Error> {
        let ask = QueryAsk {
            program: self.ctx.env().role(abi::role::VALIDATORS)?.clone(),
            query: abi::encode(read),
        };
        called(&self.ctx, QUERY, &ask, "Reply").await
    }

    async fn opened(&self, title: &str, setting: &Setting) -> Result<String, String> {
        let sealed = match setting {
            Setting::Plain(value) => return Ok(value.clone()),
            Setting::Sealed(sealed) => sealed.clone(),
        };
        let ask = SecretAsk::Open { sealed };
        let opened: Result<Vec<u8>, Error> = called(&self.ctx, SECRETS, &ask, "Vec<u8>").await;
        let value = opened.ok().and_then(|value| String::from_utf8(value).ok());
        value.ok_or_else(|| format!("{title} did not open on this node: fill it in again"))
    }

    async fn lane(&self, ask: &LaneAsk) -> Result<Vec<u8>, Error> {
        self.ctx.call_raw(LANE, abi::encode(ask)).await
    }

    async fn heard(&self, stream: StreamId) -> Result<Ask, Error> {
        let mut whole = Vec::new();
        loop {
            let bytes = self.lane(&LaneAsk::Read { stream }).await?;
            if bytes.is_empty() {
                let ask = open::read(&whole);
                return ask.ok_or_else(|| invalid("an ask this program does not read"));
            }
            whole.extend(bytes);
            if whole.len() > BLOCK_BYTES {
                return Err(invalid("an ask is past a block's bytes"));
            }
        }
    }
}

impl<K: Kind> Seat for Hosted<K> {
    type Bodies = K::Bodies;

    fn network(&self) -> String {
        let chain = &self.ctx.env().chain_id;
        String::from_utf8(chain.clone()).unwrap_or_else(|_| abi::hex(chain))
    }

    fn node(&self) -> &[u8] {
        &self.node
    }

    fn digest(&self, bytes: Vec<u8>) -> [u8; 32] {
        self.ctx.sha256(bytes)
    }

    async fn random(&self) -> Result<Label, Error> {
        let ask = SecretAsk::Random { len: 32 };
        let bytes: Vec<u8> = called(&self.ctx, SECRETS, &ask, "Vec<u8>").await?;
        let label = bytes.try_into();
        label.map_err(|_| invalid("the halo answered other than 32 random bytes"))
    }

    async fn reach(&self, kept: &Kept) -> Result<K::Bodies, String> {
        let mut settings = Vec::new();
        for (name, setting) in &kept.settings {
            settings.push((name.clone(), self.opened(name, setting).await?));
        }
        K::reach(self.ctx.clone(), &settings.into())
    }

    async fn place(&self) -> Result<Option<Kept>, Error> {
        PLACES.row_of(&self.ctx, &self.ctx.env().program, &self.node)
    }

    async fn network_answers(&self, computer: &[u8]) -> Result<bool, Error> {
        let members = match self.validators(&closed::Read::Members).await? {
            closed::Reply::Members(members) => members,
            other => return Err(unexpected_reply("validators", "Members", &other)),
        };
        if members.iter().any(|member| member.key == computer) {
            return Ok(true);
        }
        match self.validators(&closed::Read::QueryPolicy).await? {
            closed::Reply::QueryPolicy(policy) => Ok(policy != QueryPolicy::Closed),
            other => Err(unexpected_reply("validators", "QueryPolicy", &other)),
        }
    }

    async fn heard_of(&self, label: &Label) -> Result<Option<Option<Standing>>, Error> {
        let program = self.blobs()?;
        let query = abi::encode(&Query::Storages);
        let ask = QueryAsk { program, query };
        let network = match called(&self.ctx, QUERY, &ask, "Reply").await? {
            Reply::Storages(network) => network
                .read()
                .ok_or_else(|| unexpected_reply("blobs", "Storages", &network))?,
            other => return Err(unexpected_reply("blobs", "Storages", &other)),
        };
        let mut listed = network.listed().into_iter();
        let here = listed.find(|(storage, _)| storage.label == *label && storage.node == self.node);
        Ok(here.map(|(_, standing)| standing))
    }

    async fn stowed(&self, seen: u64, blobs: &[Custody]) -> Result<Vec<Option<Stowed>>, Error> {
        let blobs = blobs.iter().map(|blob| blob.id).collect();
        let ask = QueryAt {
            height: seen,
            program: self.blobs()?,
            query: abi::encode(&Query::Stowed { blobs }),
        };
        match called(&self.ctx, QUERY_AT, &ask, "Reply").await? {
            Reply::Stowed(stowed) => stowed.into_iter().map(known).collect(),
            other => Err(unexpected_reply("blobs", "Stowed", &other)),
        }
    }

    async fn alone(&self) -> Result<(), Error> {
        self.ctx.call_raw(HOLD, Vec::new()).await.map(drop)
    }

    async fn speaks(&self) -> Result<bool, Error> {
        self.takes(SPEAKS).await
    }

    async fn bodies(&self, ids: Vec<BlobId>) -> Result<Vec<Option<Blob>>, Error> {
        let ask = BlobsRead { ids };
        called(&self.ctx, BLOBS_READ, &ask, "Vec<Option<Blob>>").await
    }

    async fn land(&self, op: &Op) -> Result<(), Error> {
        let asked = (self.ctx.env().program.clone(), abi::encode(op));
        self.ctx.call_raw(LAND, abi::encode(&asked)).await.map(drop)
    }
}

/// Answers the ask a node opened `stream` with, then has the network hear how the place does.
pub(crate) async fn served<K: Kind>(
    seat: &Hosted<K>,
    asker: &[u8],
    stream: StreamId,
) -> Result<(), Error> {
    let ask = seat.heard(stream).await?;
    let answer = answered(seat, asker, ask).await?;
    let bytes = abi::encode(&answer);
    seat.lane(&LaneAsk::Write { stream, bytes }).await?;
    seat.lane(&LaneAsk::Finish { stream }).await?;
    let stopped = match answer {
        Answer::Stopped(why) => Some(why),
        Answer::Body(_) | Answer::Lacks | Answer::Each(_) => None,
    };
    says(seat, stopped).await
}
