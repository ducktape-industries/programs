//! The halo program's interface: its lanes, the nodes that list themselves, what each one's owner
//! lets it take and run, and the slots placed on them, as its callers speak to it.
#[cfg(not(target_arch = "wasm32"))]
pub mod mock;
mod placements;
mod powers;
pub mod tables;

pub use abi::carrier::Runs;
pub use abi::open::{Later, Open};
pub use abi::role::halo::{
    Capability, Class, Coordinator, Coordinators, Grants, Lane, LaneId, MAX_NAME, MAX_PAGE,
    Placement, PlacementId, Share, Slot,
};
use abi::role::halo::{QUERY, QueryAsk, SUBMIT};
use abi::{AccountNumber, BlobId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use placements::{open_slots_key, rows_of_running, slots_key};
pub use powers::{
    all_it_does, allows, does_there, lacking, letting_in, offering, placed_with, placing, unheld,
    waits_for_owners,
};
use program::{Ctx, Error, ExecCtx, QueryCtx, Reply as Wanted, decoded, unexpected_reply};
pub use tables::{HEARS, NODES, PLACED_FOR, TERMS};

pub const PROGRAM: &str = "halo";

/// How many nodes that no account claimed stay listed: one more takes the place of the one that has
/// waited longest, since any key lists itself.
pub const WAITING_PLACES: u64 = 32_768;

/// How many bytes a computer calls itself by at most, as many as a host name has: it says so before
/// any account answers for it.
pub const LONGEST_COMPUTER_NAME: usize = 255;

/// Whether `grant` is a power over the computer the code runs on, which a program has there only where
/// that computer's owner placed it with that power (`Op::Place`). The two that aren't speak to the
/// network alone: they run and read nothing there.
pub fn over_a_computer(grant: Capability) -> bool {
    !matches!(grant, Capability::Submit | Capability::Lane)
}

pub fn asks_to(grant: Capability) -> &'static str {
    match grant {
        Capability::Http => "Call out to the web",
        Capability::Secrets => "Keep its keys sealed on that node",
        Capability::Process => "Run commands in a sandbox there",
        Capability::Workdir => "Keep a folder of its own",
        Capability::Submit => "Write to the network, signed as that node",
        Capability::Lane => "Take connections from other computers",
        Capability::Shell => "Run any command as the person who opened the app there",
        Capability::Screen => "See the screen",
        Capability::Input => "Move the mouse and type",
        Capability::Loopback => "Call the servers that listen only inside that computer",
        Capability::Command => "Start the commands a person approved for it there",
        Capability::Other(_) => "Do something too new to name here",
    }
}

pub fn open_lane(ctx: &ExecCtx, name: &str, cap: Class) -> Result<(), Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let name = name.to_owned();
    match ctx.query(halo.clone(), &Query::Lane { name: name.clone() })? {
        Reply::Lane(Some(_)) => {}
        Reply::Lane(None) => {
            ctx.emit(halo, &Op::Open { name, cap }, Wanted::None);
        }
        other => return Err(unexpected_reply(&halo, "Lane", &other)),
    }
    Ok(())
}

/// The account that claimed `node`, or none where no one did or the node is not listed.
pub fn claimed_owner(ctx: &QueryCtx, node: &[u8]) -> Result<Option<AccountNumber>, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    match ctx.query(&halo, &Query::Node { key: node.to_vec() })? {
        Reply::Node(listed) => Ok(listed.and_then(|listed| listed.owner)),
        other => Err(unexpected_reply(&halo, "Node", &other)),
    }
}

/// The other key of the computer `key` is of, a node's for its halo's and the other way round, or none
/// where the computer has the one alone.
pub fn beside(ctx: &QueryCtx, key: &[u8]) -> Result<Option<Vec<u8>>, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    match ctx.query(&halo, &Query::Beside { key: key.to_vec() })? {
        Reply::Beside(other) => Ok(other),
        other => Err(unexpected_reply(&halo, "Beside", &other)),
    }
}

/// The one key to keep and show what a computer did by, so that whoever counts by computer counts by the
/// same: the one it is a member of the network with. Placed code runs and signs under the key of its
/// halo, and a computer that keeps the chain is a member with that of the `node` beside it.
pub fn computer(halo: &[u8], node: Option<Vec<u8>>) -> Vec<u8> {
    node.unwrap_or_else(|| halo.to_vec())
}

/// As [`ExecCtx::signed_by_an_account`], for a program whose placed code signs its ops with the
/// node's own key: a node an account claimed passes too. A claim gives a node's key an account,
/// but one claimed before claims did may hold none yet.
pub fn signed_by_an_account_or_node(ctx: &ExecCtx) -> Result<(), Error> {
    let Err(refused) = ctx.signed_by_an_account() else {
        return Ok(());
    };
    match claimed_owner(ctx, &ctx.env().signer()?) {
        Ok(Some(_)) => Ok(()),
        _ => Err(refused),
    }
}

pub async fn placed_opens(
    ctx: &Ctx,
    lanes: &[impl AsRef<str>],
    open: &impl BorshSerialize,
) -> Result<(), Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    for lane in lanes {
        let name = lane.as_ref().to_owned();
        let asked = QueryAsk {
            program: halo.clone(),
            query: abi::encode(&Query::Lane { name }),
        };
        let listed = ctx.call_raw(QUERY, abi::encode(&asked)).await?;
        match decoded::<Reply>(&halo, "Reply", &listed)? {
            Reply::Lane(Some(_)) => {}
            Reply::Lane(None) => {
                let sent = (ctx.env().program.clone(), abi::encode(open));
                return ctx.call_raw(SUBMIT, abi::encode(&sent)).await.map(drop);
            }
            other => return Err(unexpected_reply(&halo, "Lane", &other)),
        }
    }
    Ok(())
}

/// A halo listed by its own key: a peer hint, never a seat.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Node {
    pub key: Vec<u8>,
    /// The account that claimed the node: it alone says what the node runs and whom that answers.
    pub owner: Option<AccountNumber>,
    /// The account the node's own Register asks to claim it.
    pub asks: Option<AccountNumber>,
    pub since: u64,
}

/// Lanes from the vote or their namespace's program; nodes by own key; slots by the node's owner.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Lists `name` at the next free id, enabled and not pinned.
    Open { name: String, cap: Class } = 0,
    /// Changes the cap and whether the lane is served; the id stays.
    /// A pinned lane refuses `enabled: false` (`invalid_input`).
    Set {
        name: String,
        cap: Class,
        enabled: bool,
    } = 1,
    /// Unlists `name`; its id is never handed out again. A pinned lane
    /// refuses it (`invalid_input`).
    Close { name: String } = 2,
    /// Lists the signing key as a node and asks `owner` to claim it; the owner stays
    /// whoever claimed it until a Claim of the account asked.
    Register { owner: AccountNumber } = 3,
    /// Unlists the signing key with its slots, a page at a time; then the key's account stops acting.
    Leave = 4,
    /// Takes a program off a node, with all its owner let it do there: the node's owner, the node itself or
    /// the program itself.
    Unplace { id: PlacementId } = 6,
    /// The account a node's Register asks binds itself as owner; it or the owner gives the key its account.
    /// Where another account owned it, what ran there ends: the new owner said yes to none of it.
    /// The key alone tells one computer from another, and its own terminal shows it too: a name is
    /// whatever the computer calls itself.
    Claim { node: Vec<u8> } = 8,
    /// As `Place` for the owner alone, whose yes `AllowProgram` said before; from the vote or the program's
    /// placers, for everyone and the network's work, where the owner said so with `Attach` too. Read for the
    /// views, requests and foundings of the release before `Place`, as are `Allow`, `Attach`,
    /// `ChangeAllowed`, `PlaceFor`, `ForOwners`, `LendTo` and `AllowProgram`: nothing new sends one of them.
    PlaceOn {
        node: Vec<u8>,
        program: String,
        folder: Option<String>,
    } = 9,
    Terms {
        id: PlacementId,
        terms: Option<Terms>,
    } = 11,
    Optional {
        program: String,
        grants: Vec<Capability>,
    } = 13,
    Grants {
        program: String,
        grants: Option<Grants>,
    } = 14,
    /// Refused, naming `Place` and `Unplace`: what a node takes is what its owner placed there.
    Allow {
        node: Vec<u8>,
        grants: Vec<Capability>,
    } = 15,
    /// Whether a node's owner lets the vote place on it (`PlaceOn`). Without `attached`, what everyone used
    /// there answers the owner alone.
    Attach { node: Vec<u8>, attached: bool } = 16,
    /// The vote or the program itself names the policy whose accounts say, as the vote does, which of its
    /// slots get the work that names no computer (`Terms::labels` and `Terms::reserved`), or none.
    PlacersOf {
        program: String,
        policy: Option<u64>,
    } = 17,
    /// Its owner, the account it asks while it has no owner, or the vote unlists a node with its
    /// slots, a page at a time; its key stops acting.
    Unlist { node: Vec<u8> } = 18,
    /// The validators' vote names the coordinators the network's nodes meet at, the whole list;
    /// the sequence goes up by one.
    Coordinators { list: Vec<Coordinator> } = 19,
    /// A program names its own op, by its tag, that halo has the scheduler run on it, from halo, in
    /// the next block when a node takes less of its work: it stops running it, loses a grant it ran
    /// with, or its slot's terms change; and once a node is off the list, whether or not it ran it.
    /// The op's fields are the node's key and a limit, a u64.
    Hears { lost: u8 } = 20,
    /// The signing node says why its computer can do none of a grant, or not all of one it takes, the
    /// whole list.
    Lacks { grants: Vec<(Capability, String)> } = 21,
    /// The next page of the moves an upgrade starts; halo books each itself. Any account.
    CarryOn = 22,
    /// Moves the next page of a renamed program's slots to the id it runs under; halo books it.
    Follow { program: String } = 23,
    /// Refused as `Allow` is.
    ChangeAllowed {
        node: Vec<u8>,
        add: Vec<Capability>,
        remove: Vec<Capability>,
    } = 24,
    /// Changes one slot's terms label by label and caller by caller, the rest as they are. Its callers are
    /// the node's owner's to say, its labels and whether it is reserved the vote's or the program's placers'.
    ChangeTerms {
        id: PlacementId,
        add_labels: Vec<String>,
        remove_labels: Vec<String>,
        reserved: Option<bool>,
        add_callers: Vec<AccountNumber>,
        remove_callers: Vec<AccountNumber>,
    } = 25,
    /// The vote adds grants and targets to a program's row and takes some off it, the rest as they are.
    ChangeGrants {
        program: String,
        add: Grants,
        remove: Grants,
    } = 26,
    /// The vote adds to a program's optional grants and takes some back, the rest as they are.
    ChangeOptional {
        program: String,
        add: Vec<Capability>,
        remove: Vec<Capability>,
    } = 27,
    /// The vote lists coordinators, or moves one listed to the address named, and takes keys off.
    ChangeCoordinators {
        add: Vec<Coordinator>,
        remove: Vec<Vec<u8>>,
    } = 28,
    /// The node's owner, or an account the owner let in by name to a program that has a shell there, has the
    /// node's computer start its halo again, and the node that runs it.
    StartAgain { node: Vec<u8> } = 29,
    /// A computer leaves the network whole, by any key of its: its seat in valset, its place on the
    /// list, its slots and what each program keeps of it. Sent by its own key, its owner or the vote.
    TakeOut { node: Vec<u8> } = 33,
    /// The signing key says that `key` is of the same computer, as a node and the halo it runs beside
    /// it are. It holds once each has said so of the other, and `TakeOut` of either then takes both.
    Beside { key: Vec<u8> } = 34,
    /// Lists the signing key as a node named `name`, owned by whom `invite` is for: at once where
    /// that is who made it, which uses it up, else once they claim it. It reads that this op is
    /// there before any account knows it, which a closed network allows of a program anyone may
    /// ask something.
    RegisterInvited {
        name: String,
        invite: Vec<u8>,
        proof: Vec<u8>,
    } = 35,
    /// As `Place` for exactly `callers`, or, with none named, for the owner, the agents they have at each call
    /// and whoever `LendTo` names; `AllowProgram` said that owner's yes before.
    PlaceFor {
        node: Vec<u8>,
        program: String,
        callers: Option<Vec<AccountNumber>>,
    } = 36,
    /// Changes nothing: every program works for whom the computer's owner names.
    ForOwners {
        program: String,
        starts: Option<bool>,
    } = 37,
    /// The slots `PlaceFor` made for the sender with no callers named answer `add` and their agents too.
    /// `remove` is refused, naming `ChangeTerms`.
    LendTo {
        add: Vec<AccountNumber>,
        remove: Vec<AccountNumber>,
    } = 38,
    /// The part of `Place` that says what a program may do there, without placing it, and what takes some of
    /// it back. The slot ends, and `Removed` names it, where what is taken back is something the program
    /// needs, or something it may have besides that another program's placement keeps on that computer's
    /// list.
    AllowProgram {
        node: Vec<u8>,
        program: String,
        add: Vec<Capability>,
        remove: Vec<Capability>,
    } = 39,
    /// The vote has the network found by its link through these of its coordinators, by key, the
    /// whole choice; through none, it is found nowhere. Each keeps what `OPENS_BY_LINK` says for as
    /// long as it is chosen, and one taken off the list is chosen no more.
    OpenByLink { through: Vec<Vec<u8>> } = 40,
    /// A person lets one program start one command on one computer, by `name`, and talk with it while it
    /// runs. The person is whoever owns the computer, or manages the agent that owns it. It lets the program
    /// have `Capability::Command` there as well, and takes the place of what stood under that name.
    ApproveCommand {
        node: Vec<u8>,
        program: String,
        name: String,
        command: Command,
    } = 41,
    /// That person, or the computer's owner, takes one back: the computer stops it where it runs.
    TakeBackCommand {
        node: Vec<u8>,
        program: String,
        name: String,
    } = 42,
    /// The node's owner says how much of the computer the network may use, the whole of it: a kind left
    /// at none is used without a limit.
    LimitUse { node: Vec<u8>, to: Open<Share> } = 43,
    /// The signing node says the most its halo can hold what it starts to, none of a kind it can hold to
    /// no limit.
    Lends { most: Open<Share> } = 44,
    /// The node's owner puts a program on it, says what it may do there (`does`, of which what is no power
    /// over a computer is left out) and whom it answers beside the owner. A program has a power over a
    /// computer by this alone: no vote, no new version of its code and no placement of another program gives
    /// it one. One that stands there keeps its slot and gets both besides what it has. `Placed` answers it.
    Place {
        node: Vec<u8>,
        program: String,
        does: Vec<Capability>,
        callers: Callers,
    } = 45,
    /// The node's owner has every program on it, now and later, answer everyone in the network, or each
    /// answer its own list again.
    OpenMachine { node: Vec<u8>, open: bool } = 46,
    /// The network sends `program`'s work that names no computer to `node` as well, or no longer: its slot
    /// there is reserved or not, as `ChangeTerms` says it by the slot's id. The vote, or the program's
    /// placers.
    SendWork {
        node: Vec<u8>,
        program: String,
        sends: bool,
    } = 47,
}

/// Whom a program placed on a computer answers.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Callers {
    /// Every account of the network, and what asks with none, such as a repository's checks.
    Everyone = 0,
    /// Beside the computer's owner, which may be nobody.
    Named(Vec<AccountNumber>) = 1,
}

/// A command as a person approves it. What the computer starts is this and nothing else.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Command {
    /// An absolute path on that computer, as is `parts` and `folder`.
    pub file: String,
    /// What the file is started with, after itself.
    pub words: Vec<String>,
    /// The folder of the rest of it, where it is more than one file.
    pub parts: Option<String>,
    /// The checksum the computer finds as it starts it (`abi::role::halo::Approved`). With none nothing
    /// starts, and the program is told the one that is there.
    pub sha256: Option<[u8; 32]>,
    /// Its home, and the one place it writes.
    pub folder: String,
    /// The TCP ports it reaches on the internet, 53 among them where it resolves names.
    pub connect: Vec<u16>,
}

impl Command {
    /// The file and its words as a person reads them: in quotes where one would read as several, or as
    /// none.
    pub fn line(&self) -> String {
        let each = std::iter::once(&self.file).chain(&self.words);
        let quoted = each.map(|word| {
            let reads_as_one = !word.is_empty() & !word.contains([' ', '"', '\'', '\\']);
            match reads_as_one {
                true => word.clone(),
                false => format!("{word:?}"),
            }
        });
        quoted.collect::<Vec<_>>().join(" ")
    }

    pub fn ports(&self) -> String {
        let ports: Vec<String> = self.connect.iter().map(u16::to_string).collect();
        ports.join(", ")
    }
}

/// One slot's terms: the labels a want names it by, whether it takes only wants naming one of
/// them, and the accounts that may call it (anyone when none).
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Terms {
    pub labels: Vec<String>,
    pub reserved: bool,
    pub callers: Option<Vec<AccountNumber>>,
}

impl Terms {
    pub fn takes(&self, wanted: &[String], caller: Option<AccountNumber>) -> bool {
        let carried = wanted.iter().all(|label| self.labels.contains(label));
        let named_when_reserved = !self.reserved || !wanted.is_empty();
        let called = match (&self.callers, caller) {
            (None, _) => true,
            (Some(callers), Some(caller)) => callers.contains(&caller),
            (Some(_), None) => false,
        };
        carried & named_when_reserved & called
    }

    /// The label that names `node` itself, where the slot there carries it: a call that names the
    /// computer wants it, since the slot its owner placed asks for it and an older one has none.
    pub fn naming(&self, node: &[u8]) -> Option<String> {
        let label = node_label(node);
        self.labels.contains(&label).then_some(label)
    }
}

pub fn node_label(node: &[u8]) -> String {
    format!("node={}", abi::hex(node))
}

/// What a node takes: `allowed`, what its owner placed its programs with, and `takes`, those of it that its
/// computer can do. `chain_places` is what `Op::Attach` said last.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Hosting {
    pub node: Node,
    pub chain_places: bool,
    pub allowed: Vec<Capability>,
    pub takes: Vec<Capability>,
}

/// The account a listed node's key writes as, or why it has none; neither until its owner claims it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Writes {
    pub account: Option<AccountNumber>,
    pub why: Option<String>,
}

/// The slots an op took off a node, and whether more are left for the same op sent again.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Removed {
    pub slots: Vec<PlacementId>,
    pub more: bool,
}

/// What `Op::Place` answers: where the program stands, and what of it is not in force yet.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Placed {
    pub slot: PlacementId,
    /// What its owner lets it do there and the network lets it do on no computer. It has each of these there
    /// as soon as the validators' vote lets it (`Op::ChangeOptional`, `Op::ChangeGrants`).
    pub waits_for_vote: Vec<Capability>,
}

/// The policy whose admitted accounts say which slots of one program get the work that names no computer.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ProgramPlacers {
    pub program: String,
    pub policy: u64,
}

/// One program's grants row, as the validators' vote set it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ProgramGrants {
    pub program: String,
    pub grants: Grants,
}

/// A slot its node cannot run and why, as the node told it of the program's live code.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Unrunnable {
    pub id: PlacementId,
    pub program: String,
    pub code: BlobId,
    pub why: String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Ask,
)]
#[ask(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// Every listed lane, in id order (at most 256).
    #[ask(Reply::Lanes(Vec<Lane>))]
    Lanes,
    #[ask(Reply::Lane(Option<Lane>))]
    Lane { name: String },
    /// Nodes in key order after `after`, at most `limit` (MAX_PAGE).
    #[ask(Reply::Nodes { height: u64, nodes: Vec<Node>, next: Option<Vec<u8>> })]
    Nodes {
        after: Option<Vec<u8>>,
        limit: Option<u32>,
    },
    #[ask(Reply::Node(Option<Node>))]
    Node { key: Vec<u8> },
    /// The placements on `node` in id order after `after`.
    #[ask(Reply::Placements { height: u64, placements: Vec<Placement>, next: Option<PlacementId> })]
    Placements {
        node: Vec<u8>,
        after: Option<PlacementId>,
        limit: Option<u32>,
    },
    #[ask(Reply::Placement(Option<Placement>))]
    Placement { id: PlacementId },
    #[ask(Reply::Nodes { height: u64, nodes: Vec<Node>, next: Option<Vec<u8>> })]
    NodesOf {
        owner: AccountNumber,
        after: Option<Vec<u8>>,
        limit: Option<u32>,
    },
    #[ask(Reply::Terms(Option<Terms>))]
    Terms { id: PlacementId } = 8,
    #[ask(Reply::Machine(Option<Vec<Capability>>))]
    Machine { key: Vec<u8> },
    #[ask(Reply::Optional(Vec<Capability>))]
    Optional { program: String } = 11,
    #[ask(Reply::Grants(Option<Grants>))]
    Grants { program: String },
    /// What one node's owner rules for it, or none for an unlisted key.
    #[ask(Reply::Hosting(Option<Hosting>))]
    Hosting { key: Vec<u8> },
    /// Programs' placers in program order after `after`, at most `limit` (MAX_PAGE).
    #[ask(Reply::PlacersOf { height: u64, placers: Vec<ProgramPlacers>, next: Option<String> })]
    PlacersOf {
        after: Option<String>,
        limit: Option<u32>,
    },
    /// Programs' grants rows in program order after `after`, at most `limit` (MAX_PAGE).
    #[ask(Reply::GrantsOf { height: u64, grants: Vec<ProgramGrants>, next: Option<String> })]
    GrantsOf {
        after: Option<String>,
        limit: Option<u32>,
    },
    /// The admitted slots of `program` in node key order after `after`, at most `limit` (MAX_PAGE).
    #[ask(Reply::SlotsOf { height: u64, placements: Vec<Placement>, next: Option<Vec<u8>> })]
    SlotsOf {
        program: String,
        after: Option<Vec<u8>>,
        limit: Option<u32>,
    },
    /// `program`'s admitted slot on `node`, or none; an idle one is `PlacedSlot`'s to answer.
    #[ask(Reply::SlotOf(Option<Placement>))]
    SlotOf { program: String, node: Vec<u8> },
    /// The coordinators the network's nodes meet at, with the list's sequence.
    #[ask(Reply::Coordinators(Coordinators))]
    Coordinators,
    /// The account `key` writes as, or why it has none; none for an unlisted key.
    #[ask(Reply::Writes(Option<Writes>))]
    Writes { key: Vec<u8> },
    /// The slots `node` told it cannot run, in id order after `after`, at most `limit` (MAX_PAGE).
    #[ask(Reply::Unrunnable { height: u64, slots: Vec<Unrunnable>, next: Option<PlacementId> })]
    Unrunnable {
        node: Vec<u8>,
        after: Option<PlacementId>,
        limit: Option<u32>,
    },
    /// What each listed node's halo says it runs, in node key order after `after`, at most
    /// `limit` (MAX_PAGE).
    #[ask(Reply::Running { height: u64, running: Vec<Running>, next: Option<Vec<u8>> })]
    Running {
        after: Option<Vec<u8>>,
        limit: Option<u32>,
    },
    /// The slot of `program` with the highest id among those whose terms take a call from anyone
    /// that names no label, running now or idle, or none.
    #[ask(Reply::OpenSlot(Option<Slot>))]
    OpenSlot { program: String },
    /// `program`'s slot on `node`, running now or idle, or none.
    #[ask(Reply::PlacedSlot(Option<Slot>))]
    PlacedSlot { program: String, node: Vec<u8> },
    /// The other key of the computer `key` is of, once each has said so of the other (`Beside`).
    #[ask(Reply::Beside(Option<Vec<u8>>))]
    Beside { key: Vec<u8> } = 30,
    /// The nodes no account owns yet that ask `account`, in key order after `after`, at most
    /// `limit` (MAX_PAGE).
    #[ask(Reply::Asking { height: u64, nodes: Vec<Open<Asking>>, next: Option<Vec<u8>> })]
    Asking {
        account: AccountNumber,
        after: Option<Vec<u8>>,
        limit: Option<u32>,
    },
    /// What `key`'s computer cannot do and why, as it told; empty where it told nothing.
    #[ask(Reply::Lacks(Vec<(Capability, String)>))]
    Lacks { key: Vec<u8> },
    /// What `node`'s computer does and could do, one program with a grants row after another, in
    /// program order after `after`, at most `limit` (MAX_PAGE); nothing for an unlisted key.
    #[ask(Reply::Does { height: u64, programs: Vec<Open<Does>>, next: Option<String> })]
    Does {
        node: Vec<u8>,
        after: Option<String>,
        limit: Option<u32>,
    },
    /// Whether the slot `id` takes a call of `caller`'s that wants `labels`. No for a slot that is gone.
    #[ask(Reply::Takes(bool))]
    Takes {
        id: PlacementId,
        labels: Vec<String>,
        caller: Option<AccountNumber>,
    },
    /// False for every program (`Op::ForOwners`).
    #[ask(Reply::ForOwners(Option<bool>))]
    ForOwners { program: String },
    /// Whom `owner` named in `Op::LendTo`.
    #[ask(Reply::LentTo { height: u64, accounts: Vec<AccountNumber>, next: Option<AccountNumber> })]
    LentTo {
        owner: AccountNumber,
        after: Option<AccountNumber>,
        limit: Option<u32>,
    },
    /// What the owner of `node` lets each program do there (`Op::Place`), in program order after `after`, at
    /// most `limit` (MAX_PAGE).
    #[ask(Reply::May { height: u64, programs: Vec<ProgramMay>, next: Option<String> })]
    May {
        node: Vec<u8>,
        after: Option<String>,
        limit: Option<u32>,
    },
    /// The coordinators the network is found by its link through, by key (`Op::OpenByLink`).
    #[ask(Reply::OpensByLink(Vec<Vec<u8>>))]
    OpensByLink,
    /// The commands a person approved on `node` (`Op::ApproveCommand`), by program and name after
    /// `after`, at most `limit` (MAX_PAGE).
    #[ask(Reply::Commands { height: u64, commands: Vec<Open<ApprovedCommand>>, next: Option<(String, String)> })]
    Commands {
        node: Vec<u8>,
        after: Option<(String, String)>,
        limit: Option<u32>,
    },
    /// How much of `node`'s computer the network may use, and the most it can be held to.
    #[ask(Reply::Lent(Option<Open<Lent>>))]
    Lent { node: Vec<u8> },
    /// What `node`'s computer does or could do with one program, as `Does` lists it; none for an unlisted
    /// key, and for a program with no grants row or that does not run.
    #[ask(Reply::DoesThere(Option<Open<Does>>))]
    DoesThere { node: Vec<u8>, program: String },
}

/// Who may use a computer and how much of it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Lent {
    /// What its owner said (`Op::LimitUse`), none of a kind they set no limit for.
    pub share: Open<Share>,
    /// The most its halo says it can hold the network to, none of a kind it can hold to no limit; null
    /// before it said so, as one does whose release knows no limits.
    pub most: Option<Open<Share>>,
    /// Whether every program there answers everyone in the network (`Op::OpenMachine`).
    pub anyone: Later<bool>,
}

/// A command one program may start on a computer, the person who approved it, and the block they did in,
/// by which one approval is told from another that says the same.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ApprovedCommand {
    pub program: String,
    pub name: String,
    pub command: Command,
    pub by: AccountNumber,
    pub at: u64,
}

/// What a computer's owner lets one program do there.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ProgramMay {
    pub program: String,
    pub may: Vec<Capability>,
}

/// A computer that waits for an account to say it is theirs.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Asking {
    pub key: Vec<u8>,
    pub since: u64,
    /// What it calls itself, which one that brought no invite did not say.
    pub name: Option<String>,
    /// Whether claiming it starts something there: never, since its owner places each program by name.
    pub starts: bool,
}

/// What one computer does with one program: the slot it stands in, or what is in its way.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Does {
    pub program: String,
    /// True for every program.
    pub for_owners: bool,
    pub stands: Option<Stands>,
    /// What it needs that the computer cannot do, each with the computer's own reason where it told
    /// one; one it can do in part stands here with that reason.
    pub lacks: Vec<(Capability, Option<String>)>,
    /// What it needs that the owner has not let it do there.
    pub kept_back: Vec<Capability>,
    /// What the network lets it ask for there that the owner has not let it do, needed or not.
    pub asks: Later<Vec<Capability>>,
    /// What the owner lets it do there.
    pub may: Later<Vec<Capability>>,
    /// What placing it there takes, as `does` of `Op::Place`: what it needs, what it can do without but asks
    /// for with that, and what the node would hand it since another program there has it. The rest of `asks`
    /// is asked for by itself.
    pub placing: Later<Vec<Capability>>,
    /// Whom the slot answers by its owner's own list, none for everyone: `Stands::callers`, but for a
    /// computer open to everyone, whose lists hold again once it is not.
    pub listed: Later<Option<Vec<AccountNumber>>>,
}

/// A program's slot on one computer, and whom it answers.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stands {
    pub id: PlacementId,
    /// The accounts named, or none where anyone may call.
    pub callers: Option<Vec<AccountNumber>>,
    /// The computer's owner may call too, with every agent of theirs: true only until halo has written out
    /// the list of a slot it kept so before `Op::Place`.
    pub for_its_owner: bool,
    /// Why the computer cannot run the program's live code, as it told.
    pub unrunnable: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Lanes(Vec<Lane>),
    Lane(Option<Lane>),
    Nodes {
        height: u64,
        nodes: Vec<Node>,
        next: Option<Vec<u8>>,
    },
    Node(Option<Node>),
    Placements {
        height: u64,
        placements: Vec<Placement>,
        next: Option<PlacementId>,
    },
    Placement(Option<Placement>),
    Terms(Option<Terms>) = 7,
    Machine(Option<Vec<Capability>>),
    Optional(Vec<Capability>) = 10,
    Grants(Option<Grants>),
    Hosting(Option<Hosting>),
    PlacersOf {
        height: u64,
        placers: Vec<ProgramPlacers>,
        next: Option<String>,
    },
    GrantsOf {
        height: u64,
        grants: Vec<ProgramGrants>,
        next: Option<String>,
    },
    SlotsOf {
        height: u64,
        placements: Vec<Placement>,
        next: Option<Vec<u8>>,
    },
    SlotOf(Option<Placement>),
    Coordinators(Coordinators),
    Writes(Option<Writes>),
    Unrunnable {
        height: u64,
        slots: Vec<Unrunnable>,
        next: Option<PlacementId>,
    },
    Running {
        height: u64,
        running: Vec<Running>,
        next: Option<Vec<u8>>,
    },
    OpenSlot(Option<Slot>),
    PlacedSlot(Option<Slot>),
    Beside(Option<Vec<u8>>) = 30,
    Lacks(Vec<(Capability, String)>),
    Asking {
        height: u64,
        nodes: Vec<Open<Asking>>,
        next: Option<Vec<u8>>,
    },
    Does {
        height: u64,
        programs: Vec<Open<Does>>,
        next: Option<String>,
    },
    Takes(bool),
    ForOwners(Option<bool>),
    LentTo {
        height: u64,
        accounts: Vec<AccountNumber>,
        next: Option<AccountNumber>,
    },
    May {
        height: u64,
        programs: Vec<ProgramMay>,
        next: Option<String>,
    },
    OpensByLink(Vec<Vec<u8>>),
    Commands {
        height: u64,
        commands: Vec<Open<ApprovedCommand>>,
        next: Option<(String, String)>,
    },
    Lent(Option<Open<Lent>>),
    DoesThere(Option<Open<Does>>),
}

/// What one listed node's halo says it runs.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Running {
    pub node: Vec<u8>,
    pub runs: Open<Runs>,
}

/// The halo program as its callers speak to it.
pub struct Contract;

impl program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(::program::abi::role::HALO);
    const RETURNS: &'static [::program::schema::Return] = &[
        ::program::schema::returns::<Removed>("Leave"),
        ::program::schema::returns::<Removed>("Allow"),
        ::program::schema::returns::<Removed>("Unlist"),
        ::program::schema::returns::<Removed>("ChangeAllowed"),
        ::program::schema::returns::<Removed>("TakeOut"),
        ::program::schema::returns::<Removed>("AllowProgram"),
        ::program::schema::returns::<Removed>("ApproveCommand"),
        ::program::schema::returns::<Placed>("Place"),
    ];
}

/// A lane the network is founded with.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Founded {
    pub name: String,
    pub cap: Class,
    pub pinned: bool,
}

/// The founding lanes, listed in order from id 0. The founding's params may go on past it with
/// the `Coordinators` the founder's node held, list and sequence; params that end here found none.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Genesis {
    pub lanes: Vec<Founded>,
    pub grants: Vec<(String, Grants)>,
    pub optional: Vec<(String, Vec<Capability>)>,
    /// Read past, and written empty: who may use a program on a computer is what its owner says as they
    /// place it. Params written before that was so name programs here, and the `Coordinators` stand behind.
    pub for_owners: Vec<(String, bool)>,
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Open",
            "Set",
            "Close",
            "Register",
            "Leave",
            "-",
            "Unplace",
            "-",
            "Claim",
            "PlaceOn",
            "-",
            "Terms",
            "-",
            "Optional",
            "Grants",
            "Allow",
            "Attach",
            "PlacersOf",
            "Unlist",
            "Coordinators",
            "Hears",
            "Lacks",
            "CarryOn",
            "Follow",
            "ChangeAllowed",
            "ChangeTerms",
            "ChangeGrants",
            "ChangeOptional",
            "ChangeCoordinators",
            "StartAgain",
            "-",
            "-",
            "-",
            "TakeOut",
            "Beside",
            "RegisterInvited",
            "PlaceFor",
            "ForOwners",
            "LendTo",
            "AllowProgram",
            "OpenByLink",
            "ApproveCommand",
            "TakeBackCommand",
            "LimitUse",
            "Lends",
            "Place",
            "OpenMachine",
            "SendWork"
        ]
    );
}
