//! The halo program's interface: its lanes, the nodes that list themselves, what each one's owner
//! lets it take and run, and the slots placed on them, as its callers speak to it.
mod placements;
mod powers;
pub mod tables;

pub use abi::carrier::Runs;
pub use abi::open::Open;
pub use abi::role::halo::{
    Capability, Class, Coordinator, Coordinators, Grants, Lane, LaneId, MAX_NAME, MAX_PAGE,
    Placement, PlacementId, Slot,
};
use abi::role::halo::{QUERY, QueryAsk, SUBMIT};
use abi::{AccountNumber, BlobId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use placements::{open_slots_key, rows_of_running, slots_key};
pub use powers::{allows, lacking, unheld};
use program::{Ctx, Error, ExecCtx, QueryCtx, Reply as Wanted, decoded, unexpected_reply};
pub use tables::{HEARS, NODES, PLACED_FOR, TERMS};

pub const PROGRAM: &str = "halo";

/// How many nodes that no account claimed stay listed: one more takes the place of the one that has
/// waited longest, since any key lists itself.
pub const WAITING_PLACES: u64 = 32_768;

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

pub fn close_lane(ctx: &ExecCtx, name: &str) -> Result<(), Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let name = name.to_owned();
    match ctx.query(halo.clone(), &Query::Lane { name: name.clone() })? {
        Reply::Lane(Some(lane)) if !lane.pinned => {
            ctx.emit(halo, &Op::Close { name }, Wanted::None);
        }
        Reply::Lane(_) => {}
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
    /// The account that claimed the node: it says what the node runs, takes and lets the chain place.
    pub owner: Option<AccountNumber>,
    /// The account the node's own Register asks to claim it.
    pub asks: Option<AccountNumber>,
    pub since: u64,
}

/// Lanes from the vote or their namespace's program; nodes by own key; slots by owner or chain.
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
    /// Removes a slot: the node's owner, the node itself, or on a chain-placed node its placers or the vote.
    Unplace { id: PlacementId } = 6,
    /// The account a node's Register asks binds itself as owner; it or the owner gives the key its account.
    Claim { node: Vec<u8> } = 8,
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
    /// The node's owner names the grants the node takes, within what its computer can do.
    Allow {
        node: Vec<u8>,
        grants: Vec<Capability>,
    } = 15,
    /// The node's owner turns on or off whether the chain places on the node.
    Attach { node: Vec<u8>, attached: bool } = 16,
    /// The vote or the program itself names the policy whose accounts place it, or none.
    PlacersOf {
        program: String,
        policy: Option<u64>,
    } = 17,
    /// Its owner or the vote unlists a node with its slots, a page at a time; its key stops acting.
    Unlist { node: Vec<u8> } = 18,
    /// The validators' vote names the coordinators the network's nodes meet at, the whole list;
    /// the sequence goes up by one.
    Coordinators { list: Vec<Coordinator> } = 19,
    /// A program names its own op, by its tag, that halo has the scheduler run on it, from halo, in
    /// the next block when a node takes less of its work: it stops running it, loses a grant it ran
    /// with, or its slot's terms change; and once a node is off the list, whether or not it ran it.
    /// The op's fields are the node's key and a limit, a u64.
    Hears { lost: u8 } = 20,
    /// The signing node says why its computer can do none of a grant, the whole list.
    Lacks { grants: Vec<(Capability, String)> } = 21,
    /// The next page of the moves an upgrade starts; halo books each itself. Any account.
    CarryOn = 22,
    /// Moves the next page of a renamed program's slots to the id it runs under; halo books it.
    Follow { program: String } = 23,
    /// The node's owner adds grants to those the node takes and takes some back, the rest as they are.
    ChangeAllowed {
        node: Vec<u8>,
        add: Vec<Capability>,
        remove: Vec<Capability>,
    } = 24,
    /// Changes one slot's terms label by label and caller by caller, the rest as they are.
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
    /// The node's owner, or an agent it manages, has the node's computer start its halo again, and the
    /// node that runs it.
    StartAgain { node: Vec<u8> } = 29,
    /// A computer leaves the network whole, by any key of its: its seat in valset, its place on the
    /// list, its slots and what each program keeps of it. Its own key or the vote, and its owner while
    /// no key of its is a member's.
    TakeOut { node: Vec<u8> } = 33,
    /// The signing key says that `key` is of the same computer, as a node and the halo it runs beside
    /// it are. It holds once each has said so of the other, and `TakeOut` of either then takes both.
    Beside { key: Vec<u8> } = 34,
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
}

pub fn node_label(node: &[u8]) -> String {
    format!("node={}", abi::hex(node))
}

/// What a node's owner rules for it: whether the chain places there, the grants it allows, and
/// the grants the node takes, those allowed within what its computer can do.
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

/// The policy whose admitted accounts place one program on chain-placed nodes.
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
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Genesis {
    pub lanes: Vec<Founded>,
    pub grants: Vec<(String, Grants)>,
    pub optional: Vec<(String, Vec<Capability>)>,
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
            "Beside"
        ]
    );
}
