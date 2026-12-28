//! The validators program's interface: its members and queries, its ops and votes.
mod passed;
pub mod protocol;
pub mod tools;
pub mod voters;
pub mod web;

use ::program::{AccountNumber, ProgramId};
pub use abi::carrier::Runs;
pub use abi::carrier::valset::{Grant, INVITE_NAMESPACE, Invite, registered_halo};
pub use abi::kernel::validators::{Genesis, Limits, MAX_MEMBERS, Member, QueryPolicy};
pub use abi::open::{Later, Open};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use passed::{Done, Passed, programs_changed, programs_op};
use protocol::{Activation, Adoption, Core, Import, Platform, Source, Start, Turns, Upgrade};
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
    #[tool_query(description = "The seated validators' node keys, in key order. A key acts as its computer's own account (identity of_key), and the person who casts its vote is that account's manager (identity get): a request for the vote is asked of the manager, since nobody answers one asked of the computer.", example = crate::tools::validators)]
    Validators,
    #[ask(Reply::Members(Vec<Member>))]
    #[tool_query(description = "Every member, validator or resident, with its key, address and halo.", example = crate::tools::members)]
    Members,
    #[ask(Reply::Memberships(PageResponse<Membership>))]
    #[tool_query(description = "A page of the members, in key order, each with its role.", example = crate::tools::memberships)]
    Memberships { page: PageRequest },
    #[ask(Reply::Membership(Option<Membership>))]
    #[tool_query(description = "One key's membership: its address, halo and role; null for a key that is not a member.", example = crate::tools::membership)]
    Membership { key: Vec<u8> },
    #[ask(Reply::Motions { needed: u64, page: PageResponse<Pending> })]
    #[tool_query(description = "Kept for readers built before Waiting, which answers every motion and is the one to read: a page of the motions of the first kinds alone (promote, demote, remove, door, role, queries), in their bytes' order, each with the seated validators that voted for it, and how many votes pass one now.", example = crate::tools::motions)]
    Motions { page: PageRequest },
    #[ask(Reply::Voices(Vec<Vec<u8>>))]
    #[tool_query(description = "The validators a frame signed by key votes for: key itself when it is one, else the validators whose node keys sit on active program accounts that key's account manages. Empty: key does not vote.", example = crate::tools::voices)]
    Voices { key: Vec<u8> },
    #[ask(Reply::QueryPolicy(QueryPolicy))]
    #[tool_query(description = "Whom the network answers. Signed: any key that signs its query. Open: unsigned queries too. Closed: its own accounts and computers alone, so a stranger's key reads nothing here but what lets it join by invite, and both doors take invites alone (Enroll here, Create at the identity role). A network founded before the policy existed answers Signed. Another policy is a Vote of the motion Queries, which you ask for with Ask.", example = crate::tools::query_policy)]
    QueryPolicy,
    /// The keys of the members that have no direct halo address.
    #[ask(Reply::HaloCleared(Vec<Vec<u8>>))]
    #[tool_query(description = "The keys of members with no direct halo address, whether founded or enrolled without one or cleared by the member, in key order.", example = crate::tools::halo_cleared)]
    HaloCleared,
    #[ask(Reply::ProtocolStart(Option<Start>))]
    #[tool_query(description = "The first protocol record, made at founding or by the first import vote; absent on a ledger still awaiting import.", example = crate::tools::protocol_start)]
    ProtocolStart,
    #[ask(Reply::Upgrades(PageResponse<Adoption>))]
    #[tool_query(description = "A page of enacted upgrades after the initial protocol, in activation order, including an enacted future change.", example = crate::tools::upgrades)]
    Upgrades { page: PageRequest },
    #[ask(Reply::Motions { needed: u64, page: PageResponse<Pending> })]
    #[tool_query(description = "Kept for readers built before Waiting, which answers every motion and is the one to read: Motions, with protocol imports, upgrades, binaries and web apps besides.", example = crate::tools::ballots)]
    Ballots { page: PageRequest },
    #[ask(Reply::Speaks(Vec<String>))]
    #[tool_query(description = "The node-wire extensions a member's node declares it reads, such as stated (stated fetch), in name order; empty for a key that declares none.", example = crate::tools::speaks)]
    Speaks { key: Vec<u8> },
    #[ask(Reply::Core(Option<Core>))]
    #[tool_query(description = "The node and halo binaries the vote adopted for protocol version, one entry per platform, each a blob held here by its sha256 id and length; null while it adopted none.", example = crate::tools::core)]
    Core { version: u64 },
    #[ask(Reply::Web(Option<Web>))]
    #[tool_query(description = "The web app every node of the network serves under /app: archive, the one the vote put up, a blob of kind web held here, and before, the one it replaced, held too so a vote can go back to it; null while the vote put none up, when each node serves the page it has. Another one is a Vote of the motion WebUpdate, which you ask for with Ask.", example = crate::tools::web)]
    Web,
    #[ask(Reply::ProtocolAt(Option<Activation>))]
    #[tool_query(description = "The protocol version in force at a block and the block it began at, by the upgrades enacted so far; null before the first version, or while none is recorded.", example = crate::tools::protocol_at)]
    ProtocolAt { height: u64 },
    #[ask(Reply::Decision(Option<Decision>))]
    #[tool_query(description = "What became of a motion that passed: the block of the last vote that passed it, and, for a Role motion, whether the role's program applied its op, refused it (code and why) or has not answered yet; any other, whose effect is this program's own state, stands as applied; for a Together, each: what became of each part, in its order, one that was left out as refused with its reason. A vote that answered enacted says only that the op was sent, so read this for its outcome. Null for a motion that never passed, and for one other than Role that passed before valset kept those.", example = crate::tools::decision)]
    Decision { motion: Motion },
    #[ask(Reply::Waiting { needed: u64, page: PageResponse<Open<Waiting>> })]
    #[tool_query(description = "A page of the motions waiting for votes, whatever their kind, each with the seated validators that voted for it, and how many votes pass one now. Each motion stands in its own bytes, so a reader passes over a kind it does not know and reads the rest. Pages advance over examined votes, so one can be empty with a cursor.", example = crate::tools::waiting)]
    Waiting { page: PageRequest },
    #[ask(Reply::Limits { now: Option<Limits>, next: Option<NextLimits> })]
    #[tool_query(description = "What a run and a block may spend: now, the fuel one frame may spend, the memory_bytes one run may hold and the block_fuel one block may spend, or null while the network runs without limits; next, what a vote has coming (its limits, or null for none) and from, the block it begins at, or null while nothing is coming. Other limits are a Vote of the motion Setting, which you ask for with Ask.", example = crate::tools::limits)]
    Limits,
    #[ask(Reply::Running(PageResponse<Running>))]
    #[tool_query(description = "A page of what each member's node says it runs, in key order: the commit it was built from (null where the build names none), the voted core it became (null when it runs a binary a person put there), and the highest protocol version it executes. A member whose node has said nothing is absent.", example = crate::tools::running)]
    Running { page: PageRequest },
    #[ask(Reply::Decisions(u64))]
    #[tool_query(description = "How many times the network has decided what its nodes run or which protocol version they follow: each Upgrade, UpgradeVouched, Core and CoreUpdate that passed. A CoreUpdate names this number as its previous, so one voted before a later decision never passes after it.", example = crate::tools::decisions)]
    Decisions,
    #[ask(Reply::MemberCap { members: u32 })]
    #[tool_query(description = "The most members, validators and residents together, the network admits. A vote moves it at once; one below today's membership removes no one and only refuses the next to join.", example = crate::tools::member_cap)]
    MemberCap,
    #[ask(Reply::BlockTime { now: Option<u64>, next: Option<NextBlockTime> })]
    #[tool_query(description = "The time between blocks: now, its milliseconds, or null while the network keeps the block time it was founded with and this program was never told it (a node's status answers that one); next, what a vote has coming (its millis) and from, the block it begins at, or null while nothing is coming. Another one is a Vote of the motion Setting, which you ask for with Ask.", example = crate::tools::block_time)]
    BlockTime,
    #[ask(Reply::PreparationMemory { now: u64, next: Option<NextPreparationMemory> })]
    #[tool_query(description = "The memory a validator's node may use to prepare one new program code before it signs that it did: now, its bytes; next, what a vote has coming (its bytes) and from, the block it begins at, or null while nothing is coming. Code that needs more is prepared by no node and never lands, so read it when programs' Preparations shows a code nobody signs.", example = crate::tools::preparation_memory)]
    PreparationMemory,
    #[ask(Reply::Turns(Option<Open<Turns>>))]
    #[tool_query(description = "How far the network is with the core it adopted last: the decision that adopted it (as Decisions counts them) and the version it stands under in Core; signed, whether a validator has signed a final block as that core; failed, the first validator that went back from it before any had, and why; away, the validators that said they leave to become it and are not back, in the order they said it; and source, where its binaries come from and what builds them again. While signed is false one validator alone may be away, and after failed none goes until another vote. Null while no core was adopted, or where the version in force has no word for what a node runs, when every node moves at once.", example = crate::tools::turns)]
    Turns,
    #[ask(Reply::Door { open: bool })]
    #[tool_query(description = "Whether any computer may enroll to run this network: open, or closed, when enrolling takes an invite a validator signed. Whether other networks may link with this one by themselves is crosspond's Door.", example = crate::tools::door)]
    Door,
    #[ask(Reply::Words(Option<Box<notifications_contract::Words>>))]
    #[tool_query(description = "For the notifications role alone, which hands it on to the one a notice concerns: the words of the notice change names, as this program reported it (a vote that waits for the validators the recipient manages: who proposes it, what it changes, and its link); null once that vote waits no more.", example = crate::tools::words)]
    Words {
        change: Box<notifications_contract::Reported>,
    },
    #[ask(Reply::LinkEnds(::store::ends::Endings))]
    #[tool_query(description = "What ends a wait at each of the link paths given, for whoever is about to wait there, a page at a time: web, core and rules always Comes, as the validators' vote next puts up a web app or chooses what the nodes run, and as newer rules begin. Null for a path where nothing ends a wait. An omitted limit answers one path.", example = crate::tools::link_ends)]
    LinkEnds(::store::ends::LinkEnds),
    #[ask(Reply::Asked(PageResponse<Open<Asked>>))]
    #[tool_query(description = "A page of the motions someone asked the validators' people to approve (Ask) that have not passed: each with who asked and their note, the accounts whose request at the approvals role still waits (waits_on) and those that turned it down (declined). A request is approvals' choice of valset under the key the motion's sha256 in hex, a slash and the account's number. waits_on is empty while the last decision on what the nodes run is not active yet: a core asked for meanwhile is asked once it is. It is empty too for a Begin whose version too few validators execute yet.", example = crate::tools::asked)]
    Asked { page: PageRequest },
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[tool_query(description = "Labels of valset links, sorted and deduplicated, a page at a time: a link [vote, the motion's sha256 in hex] reads as what the motion changes, once it passed too; null for a motion nobody voted for or was asked to vote for, for one that passed before valset kept it, and for a path that names none. An omitted limit returns one reference; resume the same paths with next.", example = crate::tools::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews),
    #[ask(Reply::LinkStandings(::store::standings::Standings))]
    #[tool_query(description = "How the votes valset links [vote, the motion's sha256 in hex] name stand now, sorted and deduplicated, a page at a time: waiting, with how many validators agreed and how many it takes, or over once it passed, in part where some of it was left out; since is the time of the last block that moved it. Null for a motion nobody votes for or was asked to vote for, one that passed before valset kept those times, and a path that names none. An omitted limit returns one reference; resume the same paths with next.", example = crate::tools::link_standings)]
    LinkStandings(::store::standings::LinkStandings),
    #[ask(Reply::Passed(Option<Box<Passed>>))]
    #[tool_query(description = "What a vote that passed changed and what became of it, by the motion's sha256 (the id in its link, in hex): the motion, who asked for it, the time it passed, the decision as Decision answers it, answered, the block of the last answer to an op it sent (the one it passed in where none came), and left_out, the programs whose changes the programs role left out of an op it applied, some or all of them (programs Unlanded says why for each). Null for a vote that has not passed, and for one that passed before valset kept this.", example = crate::tools::passed)]
    Passed { vote: Vec<u8> },
    #[ask(Reply::AllPassed(PageResponse<Passed>))]
    #[tool_query(description = "The votes that passed, the last one first, a page at a time, each as Passed answers it: one motion is here once, as it passed last. One that passed before valset kept this is absent.", example = crate::tools::all_passed)]
    AllPassed { page: PageRequest },
    #[ask(Reply::RulesAsked(Option<Open<Asked>>))]
    #[tool_query(description = "The one ask for newer rules that can still pass (a Begin, an Upgrade or an UpgradeVouched), as Asked answers it, for whoever needs newer rules and would ask for them: an Ask for others takes its place, and one for the same asks those who declined again. Null where nobody asked for any, or what they asked for can pass no more.", example = crate::tools::rules_asked)]
    RulesAsked,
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
    Words(Option<Box<notifications_contract::Words>>),
    LinkEnds(::store::ends::Endings),
    Asked(PageResponse<Open<Asked>>),
    LinkPreviews(::store::labels::Labels),
    LinkStandings(::store::standings::Standings),
    Passed(Option<Box<Passed>>),
    AllPassed(PageResponse<Passed>),
    RulesAsked(Option<Open<Asked>>),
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
            "TakenOut"
        ]
    );
}
