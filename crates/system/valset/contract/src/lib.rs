//! The validators program's interface: its members and queries, its ops and votes.
pub mod candidates;
mod followed;
mod guards;
mod passed;
pub mod protocol;
pub mod spending;
pub mod tools;
pub mod voters;
pub mod web;

use ::program::{AccountNumber, ProgramId};
pub use abi::carrier::Runs;
pub use abi::carrier::valset::{Grant, INVITE_NAMESPACE, Invite, registered_halo};
pub use abi::kernel::validators::{Genesis, Limits, MAX_MEMBERS, Member, QueryPolicy};
pub use abi::open::{Later, Open};
use awaits_contract::AwaitedCall;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use candidates::{Candidates, Few};
pub use followed::{follows, may_be_away};
pub use guards::counts;
pub use passed::{Done, Passed, programs_changed, programs_op, taken_out};
use protocol::{Activation, Adoption, Core, Import, Platform, Source, Start, Turns, Upgrade};
use scheduler_contract::RunRefused;
pub use store::{PageRequest, PageResponse};
use web::Web;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Op {
    Enroll {
        address: Option<String>,
        halo: String,
        invite: Option<Invite>,
    },
    Leave,
    Vote(Motion),
    SetHalo {
        halo: String,
    },
    /// The member has no direct halo address: members reach it relayed or punched through.
    ClearHalo,
    Declare {
        speaks: Vec<String>,
    },
    WithdrawInvite {
        nonce: [u8; 16],
    },
    /// Takes back the votes the signer cast for the motion.
    Unvote(Motion),
    /// A passed `Role` motion's op on its way to the role's program, in a run of valset's own.
    Carry {
        role: String,
        op: Vec<u8>,
    },
    /// Ends each open motion that can no longer pass, in a run valset booked.
    Lapse,
    /// Valset's own: tells the managers of the validators still to vote what waits for them.
    Tell,
    /// A vote for a motion as its sender knew the network once block `since` had run: one that
    /// passed in a later block takes no more votes and answers enacted.
    VoteSince {
        motion: Motion,
        since: u64,
    },
    /// Asks each person whose validators have not voted for the motion to approve it, through the
    /// approvals role; `note` says what it brings. A `Begin` of rules too few validators' nodes execute
    /// yet is kept, and people are asked once enough do.
    Ask {
        motion: Motion,
        note: String,
    },
    /// The sender turns down the request to vote for the motion.
    Decline(Motion),
    /// Brings what `Ask` asked up to who has still to vote, a page a run. valset sends it as a vote or a
    /// seat moves; whoever took a validator's votes on sends it with no `after`, since identity tells
    /// valset nothing of it.
    TellAsked {
        after: Option<Vec<u8>>,
    },
    /// valset's own: sends each op of a passed `Together` on to its role's program, one after another.
    CarryTogether(Vec<Part>),
    /// valset's own, booked for the block newer rules begin at: announces them (`Adopted::Rules`).
    Begun,
    /// valset's own: takes back one more page of what a motion asked for or passed at the time `since`
    /// takes the place of, and books the next. `after` is the thing and the ask the last page ended at.
    ReplaceAsked {
        motion: Motion,
        since: u64,
        after: (String, Vec<u8>),
    },
    /// The next page of the moves an upgrade starts; valset books each itself. Any account.
    CarryOn,
    /// valset's own: tells who asked for the motion of this sha256 and who votes that part of it was left
    /// out, once it passed and was carried out.
    TellPassed {
        vote: Vec<u8>,
    },
    /// The halo role's program takes the computer of this key out of the network: its seat goes as with
    /// `Leave`, where it holds one, and so does a vote to take it out that still waits.
    TakenOut {
        key: Vec<u8>,
    },
    /// valset's own, at the end of the block in which `by` asked for the motion or voted for it: casts the
    /// votes people entrusted to `by`, then asks whoever has still to vote.
    CastEntrusted {
        motion: Motion,
        by: AccountNumber,
    },
    /// The scheduler to valset: the run of `CastEntrusted` was refused, so everyone who has still to vote is
    /// asked.
    CastRefused {
        motion: Motion,
        refused: RunRefused,
    },
    /// valset's own, booked for the block an epoch opens at, or for the next one where several votes on
    /// halo's `TakeOut` pass at once: carries out one motion that waited for it (`Waiting::from`) and books
    /// itself for the one after.
    EpochOpened,
    /// `Ask` by somebody who says where they are: `from` is the `duck://` link the notice of how it ended
    /// opens, such as the page a link was asked for on. After `Ask` alone it opens the vote.
    AskFrom {
        motion: Motion,
        note: String,
        from: String,
    },
    /// valset's own: tells whoever asked for the motion of this sha256 how it ended, and takes back what
    /// they were told where it is open anew.
    TellAskers {
        vote: Vec<u8>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Motion {
    Promote {
        key: Vec<u8>,
    },
    Demote {
        key: Vec<u8>,
    },
    Remove {
        key: Vec<u8>,
    },
    Door {
        open: bool,
    },
    /// The validators' vote on an op of the program bound to `role`:
    /// on enactment the op runs on that program as the vote.
    Role {
        role: String,
        op: Vec<u8>,
    },
    Queries {
        policy: QueryPolicy,
    },
    ImportProtocol(Box<Import>),
    Upgrade(Upgrade),
    /// The node and halo binaries of the latest adopted protocol version, per platform.
    Core(Core),
    /// The web app every node serves: a held blob of kind `web`.
    Web {
        archive: abi::BlobId,
    },
    Setting(Setting),
    /// A core for every node and halo to become, the validators in turn (`Query::Turns`). The protocol
    /// version stays: an `Upgrade` vote begins the newer one that core executes.
    CoreUpdate(Open<CoreUpdate>),
    /// An `Upgrade` where nodes do not yet say what they execute (below `Version::Running`): who votes
    /// it says that their own node executes the version, so one vote never counts for two validators.
    UpgradeVouched(Upgrade),
    /// An `Upgrade` that names no block: it begins at the first one it can once the vote passes.
    Begin(Begin),
    /// `Web` in place of the web app it names: void once the network serves another.
    WebUpdate(WebUpdate),
    /// Several motions as one: one vote, one count and one request. Once it passes, each part that
    /// can still be carried out is, and any other is left out with its reason (`Outcome::Each`).
    Together(Vec<Part>),
}

/// One of the motions a `Motion::Together` holds, each of a kind another vote can take back.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Part {
    Core(Open<CoreUpdate>),
    Web(WebUpdate),
    /// `with` names the programs whose change in the same vote the op is for: it is sent only if none
    /// of them was left out.
    Role {
        role: String,
        op: Vec<u8>,
        with: Vec<ProgramId>,
    },
}

impl Part {
    /// The programs whose change in the same vote the part is for; none for a part of its own.
    pub fn goes_with(&self) -> &[ProgramId] {
        match self {
            Part::Role { with, .. } => with,
            Part::Core(_) | Part::Web(_) => &[],
        }
    }

    pub fn motion(&self) -> Motion {
        match self {
            Part::Core(update) => Motion::CoreUpdate(update.clone()),
            Part::Web(update) => Motion::WebUpdate(*update),
            Part::Role { role, op, .. } => Motion::Role {
                role: role.clone(),
                op: op.clone(),
            },
        }
    }
}

/// `previous` is the web app the network serves as the vote opened, `None` where the vote had put up
/// none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct WebUpdate {
    pub previous: Option<abi::BlobId>,
    pub archive: abi::BlobId,
}

/// `previous` is the version in force as the vote opened: it is void once another is decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Begin {
    pub previous: Activation,
    pub version: u64,
}

/// What the validators' vote moves of what the network runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Setting {
    /// What a frame, a run and a block may spend, `None` to run without limits.
    Limits(Option<Limits>),
    /// The most members the network admits.
    MemberCap { members: u32 },
    /// The milliseconds between blocks, above zero.
    BlockTime { millis: u64 },
    /// The bytes one preparation of new code may hold.
    PreparationMemory { bytes: u64 },
}

/// The limits a vote has coming, `None` for none at all, and the block they begin at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct NextLimits {
    pub limits: Option<Limits>,
    pub from: u64,
}

/// `previous` is how many decisions on what the nodes run stood as the vote opened
/// (`Query::Decisions`): it is void once another passes.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CoreUpdate {
    pub previous: u64,
    pub platforms: Vec<Platform>,
    pub source: Later<Option<Open<Source>>>,
}

/// The milliseconds between blocks a vote has coming, and the block they begin at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct NextBlockTime {
    pub millis: u64,
    pub from: u64,
}

/// The bytes a preparation may hold that a vote has coming, and the block they begin at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct NextPreparationMemory {
    pub bytes: u64,
    pub from: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Voted {
    Counted { votes: u64, needed: u64 },
    Enacted,
}

/// What became of a motion that passed. valset itself carries out any but a `Role` motion, which
/// then stands as applied; a `Role` motion's op is answered by the program bound to the role.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Outcome {
    /// Sent, and not answered yet.
    Sent,
    Applied,
    /// The role's program refused it: the vote stands, and the op changed nothing.
    Refused {
        code: String,
        why: String,
    },
    /// What became of each part of a `Together`, in its order; one left out reads as refused.
    Each(Vec<Outcome>),
}

impl Outcome {
    pub fn is_on_its_way(&self) -> bool {
        match self {
            Outcome::Sent => true,
            Outcome::Applied | Outcome::Refused { .. } => false,
            Outcome::Each(parts) => parts.iter().any(Outcome::is_on_its_way),
        }
    }

    /// Whether nothing of what the motion asked for was carried out.
    pub fn is_refused(&self) -> bool {
        match self {
            Outcome::Refused { .. } => true,
            Outcome::Applied | Outcome::Sent => false,
            Outcome::Each(parts) => parts.iter().all(Outcome::is_refused),
        }
    }
}

/// The last time a motion passed: at which block, and what became of it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Decision {
    pub height: u64,
    pub outcome: Outcome,
}

/// What valset announces at the subscriptions role as the validators' vote takes it up: the web app
/// every node serves, at valset/web, the binaries the nodes run, at valset/core, and the protocol
/// version in force from the block it begins at, at valset/rules. Each is told in a run of its own in
/// the block after, so nobody who hears of a vote can undo it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Adopted {
    Web(Web),
    Core(Core),
    Rules(Activation),
}

/// The kind under which valset announces an `Adopted`; a `VoteEnd` goes out as `voted`.
pub const ADOPTED_KIND: &str = "adopted";

/// What came of a vote on an op for a role's program, announced at the link it is read under,
/// valset/vote/<the motion's sha256 in hex>, in a run of its own in the block after.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct VoteEnd {
    pub role: String,
    pub op: Vec<u8>,
    pub came: VoteCame,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum VoteCame {
    Applied = 0,
    Refused {
        why: String,
    } = 1,
    /// It passed, and the op it sent as this call goes on.
    GoesOn(AwaitedCall) = 2,
    /// The motion is gone with no vote passed.
    Dropped {
        why: String,
    } = 3,
}

pub const PROGRAM: &str = "valset";

pub const OBJECT: &str = "vote";

pub const MAX_EXTENSION: usize = abi::role::halo::MAX_NAME;
pub const MAX_SPOKEN: usize = abi::role::halo::MAX_PAGE as usize;

pub fn spoken(speaks: &[String]) -> Result<(), abi::Refusal> {
    let refused = |why: String| abi::Refusal::new(abi::reason::INVALID_INPUT, why);
    if speaks.len() > MAX_SPOKEN {
        return Err(refused(format!(
            "a declaration names at most {MAX_SPOKEN} extensions, not {}",
            speaks.len()
        )));
    }
    for name in speaks {
        let sized = (1..=MAX_EXTENSION).contains(&name.len());
        let token = name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
        if !(sized && token) {
            return Err(refused(format!(
                "an extension's name is 1 to {MAX_EXTENSION} bytes of a-z, 0-9 and -, not {name:?}"
            )));
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Role {
    Validator,
    Resident,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Membership {
    pub key: Vec<u8>,
    pub address: Option<String>,
    pub halo: String,
    pub role: Role,
}

impl Membership {
    pub fn member(&self) -> Member {
        Member {
            key: self.key.clone(),
            address: self.address.clone(),
            halo: self.halo.clone(),
        }
    }
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Ask,
    ::program::Described,
)]
#[tool_about(
    "The network's members and their roles, the motions waiting for votes, and whom a key votes for."
)]
#[ask(Contract)]
pub enum Query {
    #[ask(Reply::Validators(Vec<Vec<u8>>))]
    #[tool_query(description = "The computers that sign blocks and vote, by node key, in key order. The person who votes for one is the manager of the account its key is on (identity of_key, then get): to have them vote, send Ask, which finds them itself.", example = crate::tools::validators)]
    Validators,
    #[ask(Reply::Members(Vec<Member>))]
    #[tool_query(description = "Every computer of the network, validator or resident, with its key, the address its node answers at and the host:port others reach it at (halo). Whose a computer is and what it does is halo's to answer.", example = crate::tools::members)]
    Members,
    #[ask(Reply::Memberships(PageResponse<Membership>))]
    #[tool_query(description = "The members a page at a time, in key order, each with its role, validator or resident, which Members leaves out.", example = crate::tools::memberships)]
    Memberships { page: PageRequest },
    #[ask(Reply::Membership(Option<Membership>))]
    #[tool_query(description = "Whether one key is a member: its addresses and its role, or null for a key that is none.", example = crate::tools::membership)]
    Membership { key: Vec<u8> },
    #[ask(Reply::Motions { needed: u64, page: PageResponse<Pending> })]
    #[tool_query(description = "Kept for readers older than Waiting: read that. The waiting motions of the first six kinds (promote, demote, remove, door, role, queries), with who voted for each and how many votes pass one.", example = crate::tools::motions)]
    Motions { page: PageRequest },
    #[ask(Reply::Voices(Vec<Vec<u8>>))]
    #[tool_query(description = "Which validators somebody votes for, by the key they sign with: key itself where it is one, else the validators whose node keys sit on key's own account, where that is a person's, or on active accounts it manages. Empty for a key that has no vote. A person whose account has a guard (identity's Guards) casts them by that key alone.", example = crate::tools::voices)]
    Voices { key: Vec<u8> },
    #[ask(Reply::QueryPolicy(QueryPolicy))]
    #[tool_query(description = "Who may read this network. signed: anyone whose key signs the question. open: unsigned questions too. closed: its own accounts and computers alone, and nobody new gets in without an invite, here or at identity. Under signed and open anyone who reaches the network can make an account too. To change it, read the guide's ## Opening the network to the public, then Ask for the motion queries.", example = crate::tools::query_policy)]
    QueryPolicy,
    /// The keys of the members that have no direct halo address.
    #[ask(Reply::HaloCleared(Vec<Vec<u8>>))]
    #[tool_query(description = "The keys of the members no other computer can reach by an address, in key order: they are met by their key, as one behind a home router is.", example = crate::tools::halo_cleared)]
    HaloCleared,
    #[ask(Reply::ProtocolStart(Option<Start>))]
    #[tool_query(description = "What this network began with: created, its first protocol version, the digest of its genesis block and its epoch length, or imported, the same as a later vote recorded it on a network founded before this was kept. Null on one that has not recorded it.", example = crate::tools::protocol_start)]
    ProtocolStart,
    #[ask(Reply::Upgrades(PageResponse<Adoption>))]
    #[tool_query(description = "The newer protocol versions the network voted for after its first, a page at a time, in the order they begin, one still to begin among them.", example = crate::tools::upgrades)]
    Upgrades { page: PageRequest },
    #[ask(Reply::Motions { needed: u64, page: PageResponse<Pending> })]
    #[tool_query(description = "Kept for readers older than Waiting: read that. Motions, with protocol imports, upgrades, binaries and web apps besides.", example = crate::tools::ballots)]
    Ballots { page: PageRequest },
    #[ask(Reply::Speaks(Vec<String>))]
    #[tool_query(description = "What one member's node declares it can do, in name order: found-by-link, for as long as a coordinator the network chose (halo's OpenByLink) takes the network's card from it, so the network's link leads there; and, for another node, the node-wire extensions it reads, such as stated (stated fetch). Empty for a key that declares none.", example = crate::tools::speaks)]
    Speaks { key: Vec<u8> },
    #[ask(Reply::Core(Option<Core>))]
    #[tool_query(description = "The program the network's computers run, as a vote chose it for a protocol version: its node and halo binary for each platform, each a blob held here by sha256 and length. Null where a vote chose none for that version. Running says which computers run it.", example = crate::tools::core)]
    Core { version: u64 },
    #[ask(Reply::Web(Option<Web>))]
    #[tool_query(description = "The page every node serves to a browser under /app: archive, the blob of kind web a vote put up, and before, the one it replaced, held so that a vote can go back to it. Null while no vote put one up and each node serves the page it came with. To change it, Ask for the motion web_update.", example = crate::tools::web)]
    Web,
    #[ask(Reply::ProtocolAt(Option<Activation>))]
    #[tool_query(description = "Which protocol version holds at a block and the block it began at, by what was voted so far; a height to come answers a version still to begin. Null before the first one.", example = crate::tools::protocol_at)]
    ProtocolAt { height: u64 },
    #[ask(Reply::Decision(Option<Decision>))]
    #[tool_query(description = "What came of a motion that passed: the block it passed in, and whether the program it went to applied its op (applied), refused it with a code and why (refused), or has yet to answer (sent). A Together answers each, one outcome a part in order. What valset carries out itself is applied as it passes. Null for a motion that never passed as you wrote it.", example = crate::tools::decision)]
    Decision { motion: Motion },
    #[ask(Reply::Waiting { needed: u64, page: PageResponse<Open<Waiting>> })]
    #[tool_query(description = "The motions that have a vote and wait for more, a page at a time, each with the validators that voted for it, and needed, how many votes pass one. One that has as many waits for no vote more: a Promote for its computer to say that it is on and has caught up, or, where from holds a block, any change of validators for the epoch that opens there, since too many seats changed in this one already. Those nobody has voted for yet are in Asked. Each stands in its own bytes, so a reader passes over a kind it does not know. A page can be empty and still have a next. height is the block it was read at, which VoteSince takes.", example = crate::tools::waiting)]
    Waiting { page: PageRequest },
    #[ask(Reply::Limits { now: Option<Limits>, next: Option<NextLimits> })]
    #[tool_query(description = "What the network lets one op and one block use up: now, the fuel of one frame, the memory_bytes of one run and the block_fuel of one block, or null for no limits; next, the limits a vote has coming and from, the block they begin at, or null. To change them, Ask for the motion setting.", example = crate::tools::limits)]
    Limits,
    #[ask(Reply::Running(PageResponse<Running>))]
    #[tool_query(description = "What each member's computer says it runs, a page at a time in key order: the commit it was built from, the core a vote chose that it became (null for a binary a person put there), the highest protocol version it can follow, and caught_up, the last block at which it said that it follows the network (null where it never did: it says so once as it first catches up, and again as a vote would seat it). One that has said nothing is absent.", example = crate::tools::running)]
    Running { page: PageRequest },
    #[ask(Reply::Decisions(u64))]
    #[tool_query(description = "How many times the network has decided what its computers run or which protocol version they follow. A core_update names this number as its previous, so it is void once anything else is decided: read it right before you write one.", example = crate::tools::decisions)]
    Decisions,
    #[ask(Reply::MemberCap { members: u32 })]
    #[tool_query(description = "How many computers may be members, validators and residents together. A vote moves it at once; one below today's number removes nobody and only refuses the next to join. To change it, Ask for the motion setting.", example = crate::tools::member_cap)]
    MemberCap,
    #[ask(Reply::BlockTime { now: Option<u64>, next: Option<NextBlockTime> })]
    #[tool_query(description = "How long the network waits between blocks: now, in milliseconds, or null where it keeps the time it was founded with and no vote has set one (its node's status answers that); next, the millis a vote has coming and from, the block they begin at, or null. To change it, Ask for the motion setting.", example = crate::tools::block_time)]
    BlockTime,
    #[ask(Reply::PreparationMemory { now: u64, next: Option<NextPreparationMemory> })]
    #[tool_query(description = "The memory a validator's node may use to prepare one new program: now, in bytes; next, the bytes a vote has coming and from, the block they begin at, or null. A program that needs more is prepared by no node and never starts, so read it when programs' Preparations shows one nobody signs. To change it, Ask for the motion setting.", example = crate::tools::preparation_memory)]
    PreparationMemory,
    #[ask(Reply::Turns(Option<Open<Turns>>))]
    #[tool_query(description = "How far the validators are with the core a vote chose last, which they take up in turn. away: those that left to become it and are not back, in order; signed: whether one has signed a block as it, and until then only one goes at a time; failed: the first that went back, and why, after which none goes until another vote. decision and version name the vote and where Core has its files, source what builds them again. Null while no vote chose one, or where the rules in force have no word for it.", example = crate::tools::turns)]
    Turns,
    #[ask(Reply::Door { open: bool })]
    #[tool_query(description = "Whether any computer may join without an invite. Whether other networks may link with this one by themselves is crosspond's Door, and whether people may make themselves an account identity's to say. To open or close it, Ask for the motion door.", example = crate::tools::door)]
    Door,
    #[ask(Reply::Words(Option<Box<notifier_trait::Words>>))]
    #[tool_query(description = "For the notifications role alone, which hands it to the one it concerns: the words of a notice of a vote. Null once that vote waits no more.", example = crate::tools::words)]
    Words {
        change: Box<notifier_trait::Reported>,
    },
    #[ask(Reply::LinkEnds(::store::ends::Endings))]
    #[tool_query(description = "For whoever is about to wait at a link: what ends that wait, for each path given. web, core and rules always Comes: the next web app, core or newer rules the network takes up. Null for any other. An omitted limit answers one path.", example = crate::tools::link_ends)]
    LinkEnds(::store::ends::LinkEnds),
    #[ask(Reply::Asked(PageResponse<Open<Asked>>))]
    #[tool_query(description = "What people were asked to vote for (Ask) and has not passed, a page at a time: the motion, who asked with which note, waits_on, the accounts that have not answered, and declined, those that turned it down. Whose vote went from it to a motion that changes this and more is in neither, and is asked again where that one leaves it out. Both empty: every vote went so, or the motion waits for something else first, a core for the last decision to begin, newer rules for enough validators that can follow them, a new validator for its computer to say that it is on and has caught up, or a change of validators for the next epoch (Waiting, from). A request is approvals' choice of valset under the key the motion's sha256 in hex, a slash and the account's number.", example = crate::tools::asked)]
    Asked { page: PageRequest },
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[tool_query(description = "What the votes behind vote/<sha256 in hex> links change, in words, also once they passed, a page at a time in the paths' own order, sorted and once each. Null for a path that names none, a motion nobody voted or asked for, and one that passed before valset kept them. An omitted limit answers one path; next goes on with the same paths.", example = crate::tools::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews),
    #[ask(Reply::LinkStandings(::store::standings::Standings))]
    #[tool_query(description = "How the votes behind vote/<sha256 in hex> links stand: waiting, with how many validators agreed of how many it takes, or over, in part where some of it was left out; since is the time that last moved. Null, limit and next as in LinkPreviews.", example = crate::tools::link_standings)]
    LinkStandings(::store::standings::LinkStandings),
    #[ask(Reply::Passed(Option<Box<Passed>>))]
    #[tool_query(description = "What one vote that passed changed and what came of it, by its id, the sha256 in its link: the motion, who asked, when it passed, the decision as Decision answers it, answered, the block of the last answer to an op it sent, and left_out, the programs whose changes the programs role did not take (programs' Unlanded says why). Null for one that has not passed, or passed before valset kept these.", example = crate::tools::passed)]
    Passed { vote: Vec<u8> },
    #[ask(Reply::AllPassed(PageResponse<Passed>))]
    #[tool_query(description = "Every vote that passed, the last one first, a page at a time, each as Passed answers it. A motion is here once, as it passed last.", example = crate::tools::all_passed)]
    AllPassed { page: PageRequest },
    #[ask(Reply::RulesAsked(Option<Open<Asked>>))]
    #[tool_query(description = "The one ask for newer rules that can still pass, as Asked answers it. Read it before you ask for some, since an Ask for others takes its place and one for the same asks again those who declined. Null where nobody asked for any.", example = crate::tools::rules_asked)]
    RulesAsked,
    #[ask(Reply::Seating(Option<Open<Seating>>))]
    #[tool_query(description = "Whether a resident can become a validator, for whoever is about to vote for its Promote: refused, why the vote is refused now, or null where it can pass; caught_up, the last block at which its node said that it follows the network, null where it never did; and awaited, the block from which its word is waited for while a vote for it is open. Once the votes are in, the computer takes its seat as caught_up reaches awaited, or, where other seats changed just before, once the next epoch opened and it said so again. Null for a key that is a validator or no member.", example = crate::tools::seating)]
    Seating { key: Vec<u8> },
    #[ask(Reply::Candidates(Open<Candidates>))]
    #[tool_query(description = "Whether more of the network's computers should validate, for whoever adds a computer, is asked about validators, or wants the network to outlive the loss of one. A computer that joins follows the network and keeps a full copy of it, and that needs no vote. enough is how many validators the network is better run by; validators, how many it has; caught_up, how many residents a vote could seat, by what their own nodes said. While validators and caught_up together are under enough, propose no Promote by yourself: with two or three validators a network stops whenever one is off. A node says once that it has caught up, so caught_up counts computers that have been off for months: have all of them on before the first vote. refused says why nobody can be voted in here yet, such as a memory limit nobody voted, or null.", example = crate::tools::candidates)]
    Candidates,
    #[ask(Reply::EpochValidators(Vec<Vec<u8>>))]
    #[tool_query(description = "Whose signatures the blocks of this epoch carry, by node key, in key order: the validators as they stood when the epoch opened. A computer a vote seats or unseats is in Validators, or gone from it, at once, and here as the next epoch opens, so one that is to be turned off stays on until it is gone from here. Read this one for whatever is held against a proof of a block later, such as which computers a link to this network goes by, since two votes in one epoch can leave a list in Validators that no block was ever signed by. For who votes now, read Validators.", example = crate::tools::epoch_validators)]
    EpochValidators,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Validators(Vec<Vec<u8>>),
    Members(Vec<Member>),
    Memberships(PageResponse<Membership>),
    Membership(Option<Membership>),
    Motions {
        needed: u64,
        page: PageResponse<Pending>,
    },
    Voices(Vec<Vec<u8>>),
    QueryPolicy(QueryPolicy),
    HaloCleared(Vec<Vec<u8>>),
    ProtocolStart(Option<Start>),
    Upgrades(PageResponse<Adoption>),
    Speaks(Vec<String>),
    Core(Option<Core>),
    Web(Option<Web>),
    ProtocolAt(Option<Activation>),
    Decision(Option<Decision>),
    Waiting {
        needed: u64,
        page: PageResponse<Open<Waiting>>,
    },
    Limits {
        now: Option<Limits>,
        next: Option<NextLimits>,
    },
    Running(PageResponse<Running>),
    Decisions(u64),
    MemberCap {
        members: u32,
    },
    BlockTime {
        now: Option<u64>,
        next: Option<NextBlockTime>,
    },
    PreparationMemory {
        now: u64,
        next: Option<NextPreparationMemory>,
    },
    Turns(Option<Open<Turns>>),
    Door {
        open: bool,
    },
    Words(Option<Box<notifier_trait::Words>>),
    LinkEnds(::store::ends::Endings),
    Asked(PageResponse<Open<Asked>>),
    LinkPreviews(::store::labels::Labels),
    LinkStandings(::store::standings::Standings),
    Passed(Option<Box<Passed>>),
    AllPassed(PageResponse<Passed>),
    RulesAsked(Option<Open<Asked>>),
    Seating(Option<Open<Seating>>),
    Candidates(Open<Candidates>),
    EpochValidators(Vec<Vec<u8>>),
}

/// How a resident stands before a vote that would seat it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Seating {
    /// Why the vote for it is refused now.
    pub refused: Option<String>,
    /// The last block at which its node said that it follows the network.
    pub caught_up: Option<u64>,
    /// The block from which its word is waited for, while a vote for it is open.
    pub awaited: Option<u64>,
}

/// How many validators a network has from which it goes on with one of them away.
pub const GOES_ON_WITH_ONE_AWAY: usize = 4;

/// Who validates once a motion is carried out.
pub fn validators_after(validators: &[Vec<u8>], motion: &Motion) -> Vec<Vec<u8>> {
    let goes = unseats(motion);
    let stay = validators.iter().filter(|key| !goes.contains(key));
    let comes = match motion {
        Motion::Promote { key } if !validators.contains(key) => Some(key),
        _ => None,
    };
    stay.chain(comes).cloned().collect()
}

pub fn stops_after(validators: &[Vec<u8>], motion: &Motion) -> Option<Few> {
    let left = validators_after(validators, motion).len();
    let moves_a_seat = left != validators.len();
    Few::of(left).filter(|_| moves_a_seat)
}

/// The computers a motion leaves without a validator's seat, if they had one.
fn unseats(motion: &Motion) -> Vec<Vec<u8>> {
    match motion {
        Motion::Demote { key } | Motion::Remove { key } => vec![key.clone()],
        Motion::Role { role, op } => taken_out(role, op).into_iter().collect(),
        Motion::Together(parts) => {
            let roles = parts.iter().filter_map(|part| match part {
                Part::Role { role, op, .. } => taken_out(role, op),
                Part::Core(_) | Part::Web(_) => None,
            });
            roles.collect()
        }
        _ => Vec::new(),
    }
}

/// A motion people were asked to approve, who asked, and whose answer it waits on.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Asked {
    pub motion: Open<Motion>,
    pub by: AccountNumber,
    pub note: String,
    pub waits_on: Vec<AccountNumber>,
    pub declined: Vec<AccountNumber>,
}

/// The key of the request that asks `account` to vote for the motion of this sha256, at the
/// approvals role.
pub fn request_key(motion: &[u8], account: AccountNumber) -> String {
    format!("{}/{account}", abi::hex(motion))
}

/// A motion waiting for votes, in its own bytes, and the validators still seated that cast one.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Waiting {
    pub motion: Open<Motion>,
    pub voters: Vec<Vec<u8>>,
    /// The block a motion that has its votes is carried out from, where it waits for an epoch to open.
    pub from: Later<Option<u64>>,
}

/// The kinds of `Motion` there were before `Waiting`, in the same bytes: what `Motions` and
/// `Ballots` tell their readers of. A kind added to `Motion` is not added here, and a vote for
/// `QueryPolicy::Closed`, which came later too, is left out of both answers.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Ballot {
    Promote { key: Vec<u8> },
    Demote { key: Vec<u8> },
    Remove { key: Vec<u8> },
    Door { open: bool },
    Role { role: String, op: Vec<u8> },
    Queries { policy: QueryPolicy },
    ImportProtocol(Box<Import>),
    Upgrade(Upgrade),
    Core(Core),
    Web { archive: abi::BlobId },
}

/// What one member's node says it runs.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Running {
    pub key: Vec<u8>,
    pub runs: Open<Runs>,
}

/// A motion waiting for votes, and the validators that cast one: only
/// those still seated, as the tally counts them.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Pending {
    pub motion: Ballot,
    pub voters: Vec<Vec<u8>>,
}

/// The valset program as its callers speak to it.
pub struct Contract;

impl program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(::program::abi::role::VALIDATORS);
    const RETURNS: &'static [::program::schema::Return] =
        <tools::Ops as ::program::tools::Described>::RETURNS;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_declaration_names_short_tokens_and_at_most_a_page_of_them() {
        assert!(spoken(&["stated".into(), "lane-2".into()]).is_ok());
        assert!(spoken(&[]).is_ok());
        assert!(spoken(&[String::new()]).is_err());
        assert!(spoken(&["Stated".into()]).is_err());
        assert!(spoken(&["stated fetch".into()]).is_err());
        assert!(spoken(&["a".repeat(MAX_EXTENSION)]).is_ok());
        assert!(spoken(&["a".repeat(MAX_EXTENSION + 1)]).is_err());
        assert!(spoken(&vec!["a".to_owned(); MAX_SPOKEN]).is_ok());
        assert!(spoken(&vec!["a".to_owned(); MAX_SPOKEN + 1]).is_err());
    }
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Enroll",
            "Leave",
            "Vote",
            "SetHalo",
            "ClearHalo",
            "Declare",
            "WithdrawInvite",
            "Unvote",
            "Carry",
            "Lapse",
            "Tell",
            "VoteSince",
            "Ask",
            "Decline",
            "TellAsked",
            "CarryTogether",
            "Begun",
            "ReplaceAsked",
            "CarryOn",
            "TellPassed",
            "TakenOut",
            "CastEntrusted",
            "CastRefused",
            "EpochOpened",
            "AskFrom",
            "TellAskers"
        ]
    );
}
