//! forge-sync-protocol: what crosses a link to the `crosspond/forge-sync` role. A mirroring network
//! reads the refs a page at a time after a ref name, asks a pack of what one page lacks under a
//! number of its own (`ask`), and is told the pack's blob under it, carried once by crosspond.
use abi::BlobId;
use abi::carrier::crosspond::LinkId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{AccountNumber, Error, ExecCtx, MessageId};
use protocol::{Peer, Protocol, Sending, Version};

include!(concat!(env!("OUT_DIR"), "/versions.rs"));

pub struct ForgeSync;

impl Protocol for ForgeSync {
    const ROLE: &'static str = "crosspond/forge-sync";
    const VERSIONS: &'static [Version] = VERSIONS;
    type Op = Op;
    type Answer = Answer;

    fn records() -> &'static [&'static [u8]] {
        RECORDS
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    Refs {
        repo: String,
        after: Option<String>,
        limit: u32,
    } = 0,
    Pack {
        repo: String,
        wants: Vec<String>,
        haves: Vec<String>,
        ask: u64,
    } = 1,
    Packed {
        ask: u64,
        pack: Code,
    } = 2,
    Unpackable {
        ask: u64,
        why: String,
    } = 3,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Answer {
    Refs {
        refs: Vec<Ref>,
        next: Option<String>,
    } = 0,
    Packing {
        n: u64,
    } = 1,
    Taken = 2,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Ref {
    pub name: String,
    pub oid: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Code {
    pub blob: BlobId,
    pub len: u64,
}

pub struct RefsPage {
    pub refs: Vec<Ref>,
    pub next: Option<String>,
}

pub trait ForgeSyncPeer {
    fn refs(
        ctx: &ExecCtx,
        peer: &Peer,
        repo: String,
        after: Option<String>,
        limit: u32,
    ) -> Result<RefsPage, Error>;
    fn pack(
        ctx: &ExecCtx,
        peer: &Peer,
        repo: String,
        wants: Vec<String>,
        haves: Vec<String>,
        ask: u64,
    ) -> Result<u64, Error>;
    fn packed(ctx: &ExecCtx, peer: &Peer, ask: u64, pack: Code) -> Result<(), Error>;
    fn unpackable(ctx: &ExecCtx, peer: &Peer, ask: u64, why: String) -> Result<(), Error>;
}

pub fn take<M: ForgeSyncPeer>(ctx: &ExecCtx, peer: &Peer, op: Op) -> Result<Answer, Error> {
    match op {
        Op::Refs { repo, after, limit } => {
            M::refs(ctx, peer, repo, after, limit).map(|page| Answer::Refs {
                refs: page.refs,
                next: page.next,
            })
        }
        Op::Pack {
            repo,
            wants,
            haves,
            ask,
        } => M::pack(ctx, peer, repo, wants, haves, ask).map(|n| Answer::Packing { n }),
        Op::Packed { ask, pack } => M::packed(ctx, peer, ask, pack).map(|()| Answer::Taken),
        Op::Unpackable { ask, why } => M::unpackable(ctx, peer, ask, why).map(|()| Answer::Taken),
    }
}

pub fn send(
    ctx: &ExecCtx,
    link: LinkId,
    op: &Op,
    account: AccountNumber,
    told: Option<Vec<u8>>,
) -> Result<MessageId, Error> {
    protocol::send::<ForgeSync>(
        ctx,
        Sending {
            link,
            op,
            account,
            told,
            about: Vec::new(),
        },
    )
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
