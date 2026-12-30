//! release-protocol: what crosses a link to the `crosspond/release` role. A network's release
//! follows another's channel and is told each release published in it, metadata only:
//! the bytes a release names move by crosspond's Offer and Request, once, when asked for.
use abi::BlobId;
use abi::carrier::crosspond::LinkId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{AccountNumber, Error, ExecCtx, MessageId};
use protocol::{Peer, Protocol, Sending, Version};

mod checksum;
pub use checksum::Checksum;

include!(concat!(env!("OUT_DIR"), "/versions.rs"));

impl Protocol for Op {
    const ROLE: &'static str = "crosspond/release";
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
    /// Send the asking link the channel's live releases now, and each new one as it is published.
    Follow { channel: String } = 0,
    /// Send the asking link no more of the channel's releases.
    Unfollow { channel: String } = 1,
    /// A release published in a channel the receiving network follows, with no checksum.
    Released(Released) = 2,
    /// Which release of the receiving network's own each of these codes is, a core's by its commit.
    Origins { codes: Vec<BlobId> } = 3,
    /// What the channel carries now goes together, and nothing more of it is on its way. Sent after
    /// the releases it is about.
    Bundled(Bundled) = 4,
    /// A release published in a channel the receiving network follows, with the checksum its network
    /// issued for it over the release's files and source, that network's name and the keys of its
    /// validators as it was published: the receiving network refuses one whose checksum is another.
    ReleasedWithChecksum {
        released: Released,
        validators: Vec<Vec<u8>>,
        checksum: [u8; 32],
    } = 5,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Answer {
    /// The link follows the channel.
    Following = 0,
    /// The link follows the channel no more.
    Unfollowed = 1,
    /// What the receiving network made of a release.
    Arrival(Arrival) = 2,
    /// For each code asked, in order, the last release of each channel that carried it.
    Origins(Vec<Vec<Issued>>) = 3,
    /// The receiving network knows that the channel's releases are all told.
    Bundled = 4,
}

/// A release by its channel and its number there.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Issued {
    pub channel: String,
    pub n: u64,
}

/// The n-th release of a channel, with its note, its source commit's duck:// address and its tag.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Released {
    pub channel: String,
    pub n: u64,
    pub what: What,
    pub note: String,
    pub source: Option<String>,
    pub tag: Option<String>,
}

/// The commit a `source` ends in, `duck://<network>/<repository>/commit/<its full id>`.
pub fn commit_in(source: &str) -> Option<BlobId> {
    let (_, commit) = source.rsplit_once("/commit/")?;
    let commit = abi::unhex(commit)?;
    let sha1 = <[u8; 20]>::try_from(commit.as_slice()).map(BlobId::Sha1);
    let sha256 = <[u8; 32]>::try_from(commit.as_slice()).map(BlobId::Sha256);
    sha1.or(sha256).ok()
}

impl Released {
    pub fn built_from(&self) -> Option<BlobId> {
        self.source.as_deref().and_then(commit_in)
    }

    /// The codes this release is known by: each blob it names, and a core's commit, by which a computer
    /// says what it runs (`abi::carrier::Runs`) whichever platform's binary that is.
    pub fn known_by(&self) -> Vec<BlobId> {
        let blobs = self.what.blobs().into_iter().map(|code| code.blob);
        let commit = match self.what {
            What::Core { .. } => self.built_from(),
            What::Program { .. } | What::View { .. } | What::Web { .. } => None,
        };
        blobs.chain(commit).collect()
    }
}

/// All that a channel carries as the word is sent, as one update, with what it brings in words.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Bundled {
    pub channel: String,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum What {
    /// New code for a program, and whether the publisher's own Set of it changed its params.
    Program {
        name: String,
        code: Code,
        params: Params,
    } = 0,
    /// New code for a view listed with no program behind it.
    View { name: String, code: Code } = 1,
    /// A core build: the protocol version it runs and each platform's node and halo binaries.
    Core {
        protocol: u64,
        platforms: Vec<Platform>,
    } = 2,
    /// The web app a network's nodes serve: its archive, a blob of kind web.
    Web { code: Code } = 3,
}

/// A blob by its sha256 id and length.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Code {
    pub blob: BlobId,
    pub len: u64,
}

/// One platform's binaries of a core release, such as linux-x86_64.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Platform {
    pub name: String,
    pub node: Code,
    pub halo: Code,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Params {
    /// The publisher's Set kept the program's params.
    Kept = 0,
    /// The publisher's Set changed them: code that may need params this network does not have.
    Changed = 1,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Arrival {
    /// Taken: the receiving network acts on it.
    Announced = 0,
    /// Its code runs there already or is being fetched or applied, or a newer release of the app came before it.
    AlreadyHave = 1,
    /// That network takes this program's code from another channel.
    NotSource = 2,
    /// That network runs no such program or view.
    NotRunning = 3,
}

pub fn program_subject(name: &str) -> String {
    format!("program:{name}")
}

impl What {
    pub fn subject(&self) -> String {
        match self {
            What::Program { name, .. } => program_subject(name),
            What::View { name, .. } => format!("view:{name}"),
            What::Core { .. } => "core".to_owned(),
            What::Web { .. } => "web".to_owned(),
        }
    }

    pub fn blobs(&self) -> Vec<Code> {
        match self {
            What::Program { code, .. } | What::View { code, .. } | What::Web { code } => {
                vec![code.clone()]
            }
            What::Core { platforms, .. } => platforms
                .iter()
                .flat_map(|platform| [platform.node.clone(), platform.halo.clone()])
                .collect(),
        }
    }
}

/// The messages of the release protocol: a program that implements each may fill `crosspond/release`.
pub trait Release {
    fn follow(ctx: &ExecCtx, peer: &Peer, channel: String) -> Result<(), Error>;
    fn unfollow(ctx: &ExecCtx, peer: &Peer, channel: String) -> Result<(), Error>;
    fn released(ctx: &ExecCtx, peer: &Peer, released: Released) -> Result<Arrival, Error>;
    fn origins(ctx: &ExecCtx, peer: &Peer, codes: Vec<BlobId>) -> Result<Vec<Vec<Issued>>, Error>;
    fn bundled(ctx: &ExecCtx, peer: &Peer, bundled: Bundled) -> Result<(), Error>;
    fn released_with_checksum(
        ctx: &ExecCtx,
        peer: &Peer,
        released: Released,
        validators: Vec<Vec<u8>>,
        checksum: [u8; 32],
    ) -> Result<Arrival, Error>;
}

pub fn take<M: Release>(ctx: &ExecCtx, peer: &Peer, op: Op) -> Result<Answer, Error> {
    match op {
        Op::Follow { channel } => M::follow(ctx, peer, channel).map(|()| Answer::Following),
        Op::Unfollow { channel } => M::unfollow(ctx, peer, channel).map(|()| Answer::Unfollowed),
        Op::Released(released) => M::released(ctx, peer, released).map(Answer::Arrival),
        Op::Origins { codes } => M::origins(ctx, peer, codes).map(Answer::Origins),
        Op::Bundled(bundled) => M::bundled(ctx, peer, bundled).map(|()| Answer::Bundled),
        Op::ReleasedWithChecksum {
            released,
            validators,
            checksum,
        } => M::released_with_checksum(ctx, peer, released, validators, checksum)
            .map(Answer::Arrival),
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
