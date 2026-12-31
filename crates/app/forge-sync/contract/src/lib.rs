//! The `forge-sync` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
mod examples;

pub use ::program::AccountNumber;
pub use abi::{BlobId, HashKind, NetworkId};
use awaits_role::CallBrought;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use crosspond_trait::{Carried, Delivery, LinkId, Request};
pub use forge_sync_protocol::{Code, Ref};
pub use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "ducktape-industries/forge-sync";

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Mirror {
    pub local: String,
    pub link: LinkId,
    pub repo: String,
    pub state: Syncing,
    pub synced: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Ahead {
    pub to: Option<String>,
    pub bound: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Syncing {
    Idle = 0,
    Asking {
        ask: u64,
    } = 1,
    Making {
        head: String,
    } = 2,
    Reading {
        ask: u64,
        after: Option<String>,
    } = 3,
    Stepping {
        after: Option<String>,
        bound: Option<String>,
    } = 4,
    Packing {
        ask: u64,
        n: Option<u64>,
        ahead: Ahead,
    } = 5,
    Fetching {
        ask: u64,
        parts: Vec<Code>,
        at: u32,
        request: Option<Request>,
        ahead: Ahead,
    } = 6,
    Staging {
        ask: u64,
        parts: Vec<Code>,
        at: u32,
        ahead: Ahead,
    } = 7,
    Landing {
        ahead: Ahead,
    } = 8,
    Failed {
        why: String,
    } = 9,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Pack {
    pub n: u64,
    pub link: LinkId,
    pub ask: u64,
    pub repo: String,
    pub wants: Vec<String>,
    pub haves: Vec<String>,
    pub whole: bool,
    pub state: Packing,
}

/// The repositories of this network another one may copy.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Shared {
    /// These, by name, and no other.
    These(Vec<String>) = 0,
    /// Every one there is, and each that is made later.
    All = 1,
}

/// A repository another network asked to copy that nobody here has answered.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Wish {
    /// What Share and Decline answer it by.
    pub asked: u64,
    pub repo: String,
    /// When it was asked, in unix ms.
    pub since: u64,
    /// The request in approvals that puts it before whoever holds this network's links; none where
    /// nobody was asked.
    pub approval: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sharing {
    pub repos: Shared,
    pub wish: Option<Wish>,
    /// Its last wish got a no, so what else it asks for is refused and shown to nobody until Share is
    /// sent for it.
    pub declined: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Packing {
    Open = 0,
    Begun { node: Vec<u8>, parts: Vec<Code> } = 1,
    Built { parts: Vec<Code> } = 2,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Keeps copies of a linked network's repositories in this network's forge, so that people here read, clone and build from code that lives over there. Use it when somebody wants another network's code here, or asks why such a copy, a mirror, is behind or failed (the query Mirrors says). A mirror doesn't follow by itself: after the first sync, what is pushed there comes over only when somebody sends Sync, which anyone may, so book it to keep one in step. It is read-only here, and changes are opened where the repository lives. Making one (Mirror) is for the validators' vote or the holder of forge-sync's name, over a link crosspond holds open. Code that is on no ducktape network comes in by an ordinary git push instead (forge). Its guide: `## Mirror a repository of another network`, `## When a sync fails`."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = later, description = "Bring mirror local in step now: every branch and tag comes to stand where the other network has it, those it has no more are deleted, and its head branch is taken over. Any account, while the mirror is idle or failed; while a sync goes, only the validators' vote or the holder of forge-sync's name, which starts it afresh, except while forge answers it. Refused, naming the op that opens it, while this network has the role crosspond/forge-sync shut to the mirror's link. It answers at once and ends once the mirror is in step, or with why its sync failed or was stopped, which Mirror goes on saying. No sync starts by itself afterwards.", example = crate::examples::sync)]
    Sync { local: String } = 1,
    #[tool_op(ends = at_once, description = "forge-sync books this step itself: compare mirror local's next page of refs with the proven one and push what changed, or go on to the next page. Any account may run one sooner.", example = crate::examples::compare)]
    Compare { local: String } = 2,
    #[tool_op(ends = at_once, description = "The node that began pack n alone: it cannot be built, for why. forge-sync tells the asking network and lets the pack go.", example = crate::examples::unpackable)]
    Unpackable { n: u64, why: String } = 4,
    #[tool_op(ends = at_once, description = "crosspond alone: what the network over mirror local's link answered to ask. An answer to another ask than the sync's current one is ignored.", example = crate::examples::answered)]
    Answered {
        local: String,
        ask: u64,
        delivery: Delivery,
    } = 5,
    #[tool_op(ends = at_once, description = "crosspond alone: how fetching a part of mirror local's pack ended. The end of another request than the sync's own is ignored.", example = crate::examples::carried)]
    Carried { local: String, carried: Carried } = 6,
    #[tool_op(ends = later, description = "Mirror repo of the network over link here as local, a new repository of this forge that forge-sync makes with the other's hash and head branch, owns and alone pushes to. Its first sync starts now, and no later one by itself: whoever wants what is pushed there since sends Sync. The validators' vote or the holder of forge-sync's name. link is this network's number for the link, as crosspond's Links answers it; both networks open the role crosspond/forge-sync to each other first (crosspond's Decide), and the other one runs forge-sync on a computer. It copies what that network shares with this one: a name it doesn't share fails the sync, and its people are asked once. Refused, naming the op that opens it, while this network has the role shut to that link; and if a mirror local exists, or this forge holds another account's repository of that name; a repository an ended mirror left is taken up again. It ends as Sync does, with the end of that first sync.", example = crate::examples::mirror)]
    Mirror {
        local: String,
        link: LinkId,
        repo: String,
    } = 7,
    #[tool_op(ends = later, description = "Have mirror local follow repo of the network over link from now on, and sync it from there: refs the new repository lacks are deleted, and a sync under way is stopped. For a link that closed and was made anew, or a repository that moved. The validators' vote or the holder of forge-sync's name, except while forge answers the mirror's sync. Refused, naming the op that opens it, while this network has the role crosspond/forge-sync shut to that link. The sync fails if the new repository's hash is another: end the mirror and make one under another name. It ends as Sync does.", example = crate::examples::repoint)]
    Repoint {
        local: String,
        link: LinkId,
        repo: String,
    } = 8,
    #[tool_op(ends = at_once, description = "Stop mirroring local: a sync under way is stopped, forge-sync forgets the mirror, and its repository is archived with everything it holds, so it can still be read and cloned. A later Mirror of the same name takes that repository up again. The validators' vote or the holder of forge-sync's name, except while forge answers the mirror's sync.", example = crate::examples::end)]
    End { local: String } = 9,
    #[tool_op(ends = at_once, description = "A node that runs forge-sync alone: it begins building the live pack n, and it alone adds parts to it and ends it. For a pack no node has begun, or whose node runs forge-sync no more.", example = crate::examples::begin)]
    Begin { n: u64 } = 10,
    #[tool_op(ends = at_once, description = "The node that began pack n alone: the next part of it, a pack of its own held here, whose objects build only on earlier parts, itself and what the asker has. forge-sync holds it, so the node may let its own custody go.", example = crate::examples::part)]
    Part { n: u64, part: Code } = 11,
    #[tool_op(ends = at_once, description = "The node that began pack n alone: every part of it is held. forge-sync offers them to the asking link and tells that network.", example = crate::examples::built)]
    Built { n: u64 } = 12,
    #[tool_op(ends = at_once, description = "crosspond sends this as a link closes: each mirror waiting for a pack from it fails with that reason, and each live pack asked over it is let go, a page a block until nothing waits. Any account may send it for a link that is closed.", example = crate::examples::closed)]
    Closed { link: LinkId } = 13,
    #[tool_op(ends = at_once, description = "forge-sync books this step itself: have forge take the next run of what mirror local's sync brought it, the entries of the part it holds, then the page's refs. Any account may run one sooner.", example = crate::examples::take)]
    Take { local: String } = 14,
    #[tool_op(ends = at_once, description = "forge-sync books this step itself: give up in forge the next page of what a stopped or failed sync of mirror local stored there without a ref. Any account may run one sooner. Does nothing once none is left, and while another sync of the mirror stores there: that one's end goes on with it.", example = crate::examples::unstage)]
    Unstage { local: String } = 15,
    #[tool_op(ends = at_once, description = "Say which repositories of this network the network of this id may copy, in place of whatever was said before: {\"these\": [names]} for those alone, {\"these\": []} for none, or \"all\" for every one, each made later too. A copy can't be taken back: what it copied it keeps, and from here on it gets nothing new of what is left out. It needs the role crosspond/forge-sync open to it as well (crosspond's Accept or Decide), and shutting that role forgets what was said here. asked is the number of the wish this answers, as Sharing says it, and the op is refused once that wish is over; null for a choice of your own. Whoever holds this network's links (crosspond's Holder), or the validators' vote. Refused not_found for a name this forge holds no repository under.", example = crate::examples::share)]
    Share {
        network: NetworkId,
        repos: Shared,
        asked: Option<u64>,
    } = 16,
    #[tool_op(ends = at_once, description = "Say no to the repository the network of this id asked to copy, by the number Sharing says the wish has. What it may copy already stays, and what else it asks for is refused and shown to nobody until Share is sent for it. Whoever holds this network's links (crosspond's Holder), or the validators' vote. Refused once that wish is over.", example = crate::examples::decline)]
    Decline { network: NetworkId, asked: u64 } = 17,
    #[tool_op(ends = at_once, description = "forge-sync books this step itself: put the wish asked of a linked network before whoever holds this network's links, as a request in approvals. Any account may run one sooner. Does nothing once it is there.", example = crate::examples::ask_owners)]
    AskOwners { network: NetworkId, asked: u64 } = 18,
    #[tool_op(ends = at_once, description = "awaits alone: how the validators' vote on the wish asked of a linked network ended. A no counts as Decline does.")]
    Voted {
        network: NetworkId,
        asked: u64,
        brought: CallBrought,
    } = 19,
    #[tool_op(ends = at_once, description = "forge-sync books this step itself: let go the next page of the packs the network over link asked for of repositories it may copy no longer. Any account may run one sooner, and what it may copy stays.", example = crate::examples::unshared)]
    Unshared { link: LinkId, after: Option<String> } = 20,
    #[tool_op(ends = at_once, description = "For forge-sync itself after an upgrade: the next page of taking older rows over. Nobody has to send it.")]
    CarryOn = 21,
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
#[ask(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Mirror(Option<Mirror>))]
    #[tool_query(description = "One mirror, by its name here: the repository it mirrors and over which link, synced, the block it was last in step at, and state: idle between syncs, failed with why, or the step its sync is at. null for none.", example = crate::examples::one_mirror)]
    Mirror { local: String } = 0,
    #[ask(Reply::Mirrors(PageResponse<Mirror>))]
    #[tool_query(description = "Every mirror of this forge by its name here, a page at a time, each as Mirror answers it. Read it when a copy looks old.", example = crate::examples::mirrors)]
    Mirrors { page: PageRequest } = 1,
    #[ask(Reply::Pack(Option<Pack>))]
    #[tool_query(description = "Pack n a linked network asked of this forge, while it is that link's live pack of its repository: its link, repository, wants and haves, and whether a node has begun or built it, with its parts; null for none, or once its asker let it go, a newer pack replaced it or it could not be built.", example = crate::examples::pack)]
    Pack { n: u64 } = 2,
    #[ask(Reply::Sharing(Sharing))]
    #[tool_query(description = "What the network of this id may copy from this one (repos), and the repository it asked for that nobody has answered (wish). It copies nothing while crosspond has the role crosspond/forge-sync shut to it, whatever stands here.", example = crate::examples::sharing)]
    Sharing { network: NetworkId } = 3,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Mirror(Option<Mirror>) = 3,
    Mirrors(PageResponse<Mirror>) = 4,
    Pack(Option<Pack>) = 5,
    Sharing(Sharing) = 6,
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}
