//! forge-sync-protocol: what crosses a link to the `crosspond/forge-sync` role. A mirroring network
//! asks what a repository is, reads its refs a page at a time, asks a pack of what one page lacks
//! under a number of its own (`ask`), is told the pack's parts under it, and says when it is done. It
//! asks a pack by the names of refs, since those say which repository it copies: an object's id says
//! none, for a forge keeps the objects of all its repositories together. A network that copies one branch
//! as it stands asks its pack by `PackNewest`, which leaves out the history from before the copy began.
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
    /// A pack of what these refs stand at as this runs, which the answer says.
    PackRefs {
        repo: String,
        refs: Vec<String>,
        haves: Vec<String>,
        ask: u64,
    } = 7,
    /// A pack of what `branch` stands at as this runs, without the history from before `held`, a commit
    /// it stood at when it was copied last. None copies it as it stands, without any.
    PackNewest {
        repo: String,
        branch: String,
        held: Option<String>,
        ask: u64,
    } = 8,
    /// The parts of a pack asked by `PackNewest`. Each commit of `cut` has a parent that is neither in it
    /// nor `held`.
    PartsCut {
        ask: u64,
        parts: Vec<Code>,
        cut: Vec<String>,
    } = 9,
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
    PackingRefs {
        n: u64,
        /// The refs asked for that still stand, each at what the pack holds.
        refs: Vec<Ref>,
    } = 4,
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

pub struct PackOf {
    pub n: u64,
    pub refs: Vec<Ref>,
}

/// The messages of the forge-sync protocol: a program that implements each may fill
/// `crosspond/forge-sync`.
pub trait ForgeSync {
    /// None where the program answers for itself, by the `crosspond` trait's `Answer`: it refuses what
    /// is asked and keeps that it was, which a run that is refused can't.
    fn repo(ctx: &ExecCtx, peer: &Peer, repo: String) -> Result<Option<RepoIs>, Error>;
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
    fn pack_refs(
        ctx: &ExecCtx,
        peer: &Peer,
        repo: String,
        refs: Vec<String>,
        haves: Vec<String>,
        ask: u64,
    ) -> Result<PackOf, Error>;
    fn pack_newest(
        ctx: &ExecCtx,
        peer: &Peer,
        repo: String,
        branch: String,
        held: Option<String>,
        ask: u64,
    ) -> Result<PackOf, Error>;
    /// `cut` names the commits that come without a parent of theirs.
    fn parts(
        ctx: &ExecCtx,
        peer: &Peer,
        ask: u64,
        parts: Vec<Code>,
        cut: Vec<String>,
    ) -> Result<(), Error>;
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
        Op::Packed { ask, pack } => {
            M::parts(ctx, peer, ask, vec![pack], Vec::new()).map(|()| Answer::Taken)
        }
        Op::Unpackable { ask, why } => M::unpackable(ctx, peer, ask, why).map(|()| Answer::Taken),
        Op::Repo { repo } => M::repo(ctx, peer, repo).map(|is| match is {
            Some(RepoIs { hash, head }) => Answer::Repo { hash, head },
            None => Answer::Taken,
        }),
        Op::Parts { ask, parts } => {
            M::parts(ctx, peer, ask, parts, Vec::new()).map(|()| Answer::Taken)
        }
        Op::LetGo { repo, ask } => M::let_go(ctx, peer, repo, ask).map(|()| Answer::Taken),
        Op::PackRefs {
            repo,
            refs,
            haves,
            ask,
        } => M::pack_refs(ctx, peer, repo, refs, haves, ask)
            .map(|PackOf { n, refs }| Answer::PackingRefs { n, refs }),
        Op::PackNewest {
            repo,
            branch,
            held,
            ask,
        } => M::pack_newest(ctx, peer, repo, branch, held, ask)
            .map(|PackOf { n, refs }| Answer::PackingRefs { n, refs }),
        Op::PartsCut { ask, parts, cut } => {
            M::parts(ctx, peer, ask, parts, cut).map(|()| Answer::Taken)
        }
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
