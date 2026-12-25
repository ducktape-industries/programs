//! forge-sync-protocol: what crosses a link to the `crosspond/forge-sync` role. A mirroring network
//! asks what a repository is, reads its refs a page at a time, asks a pack of what one page lacks
//! under a number of its own (`ask`), is told the pack's parts under it, and says when it is done.
use abi::carrier::crosspond::LinkId;
use abi::{BlobId, HashKind};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{AccountNumber, Error, ExecCtx, MessageId};
use protocol::{Peer, Protocol, Sending, Version};

include!(concat!(env!("OUT_DIR"), "/versions.rs"));

pub const PAGE: u32 = 64;

pub fn asks_whole_packs(version: &Version) -> bool {
    VERSIONS.first() == Some(version)
}

impl Protocol for Op {
    const ROLE: &'static str = "crosspond/forge-sync";
    const VERSIONS: &'static [Version] = VERSIONS;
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
    Repo {
        repo: String,
    } = 4,
    Parts {
        ask: u64,
        parts: Vec<Code>,
    } = 5,
    LetGo {
        repo: String,
        ask: u64,
    } = 6,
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
    Repo {
        hash: HashKind,
        head: String,
    } = 3,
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

pub struct RepoIs {
    pub hash: HashKind,
    pub head: String,
}

/// The messages of the forge-sync protocol: a program that implements each may fill
/// `crosspond/forge-sync`.
pub trait ForgeSync {
    fn repo(ctx: &ExecCtx, peer: &Peer, repo: String) -> Result<RepoIs, Error>;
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
    fn parts(ctx: &ExecCtx, peer: &Peer, ask: u64, parts: Vec<Code>) -> Result<(), Error>;
    fn unpackable(ctx: &ExecCtx, peer: &Peer, ask: u64, why: String) -> Result<(), Error>;
    fn let_go(ctx: &ExecCtx, peer: &Peer, repo: String, ask: u64) -> Result<(), Error>;
}

pub fn take<M: ForgeSync>(ctx: &ExecCtx, peer: &Peer, op: Op) -> Result<Answer, Error> {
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
        Op::Packed { ask, pack } => M::parts(ctx, peer, ask, vec![pack]).map(|()| Answer::Taken),
        Op::Unpackable { ask, why } => M::unpackable(ctx, peer, ask, why).map(|()| Answer::Taken),
        Op::Repo { repo } => M::repo(ctx, peer, repo).map(|is| Answer::Repo {
            hash: is.hash,
            head: is.head,
        }),
        Op::Parts { ask, parts } => M::parts(ctx, peer, ask, parts).map(|()| Answer::Taken),
        Op::LetGo { repo, ask } => M::let_go(ctx, peer, repo, ask).map(|()| Answer::Taken),
    }
}

pub fn send(
    ctx: &ExecCtx,
    link: LinkId,
    op: &Op,
    account: AccountNumber,
    told: Option<Vec<u8>>,
) -> Result<MessageId, Error> {
    protocol::send(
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
