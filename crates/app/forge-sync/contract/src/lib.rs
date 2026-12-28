//! The `forge-sync` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
mod examples;

pub use ::program::AccountNumber;
pub use abi::{BlobId, HashKind};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use crosspond_contract::{Carried, Delivery, LinkId};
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
        request: Option<u64>,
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
    "Mirrors of linked networks' forge repositories: Mirror names a repository of the network over a link and the name of its mirror in this forge, which forge-sync creates with the other's hash and head and alone writes, and starts its first sync. A mirror does not follow by itself: what is pushed there later comes with the next Sync somebody sends, so an account that means to keep it in step books that. Sync walks the other network's refs, as its chain proves them over crosspond's crosspond/forge-sync role, and the mirror's own side by side a page at a time, and pushes each page's changes with one pack of what it lacks, its parts fetched one by one and taken by forge a run at a time, deleting the refs the other network no longer has. Repoint gives a mirror another link or repository, End ends one. It answers the same for the networks that mirror this forge: what a repository is, a page of its refs, and one live pack per link and repository, built by forge-sync's halo and offered to that link alone until its asker lets it go."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = later, description = "Sync mirror local: ask what the other repository is, setting the mirror's head to its, then walk the other network's refs, as its chain proves them, and the mirror's own a page at a time in name order, push each page's changes with one pack of what it lacks, and delete the refs the other has no more. Any account, or a node an account claimed, while the mirror is idle or failed. The vote or forge-sync's holder restarts a sync that has not ended under a fresh ask, cancelling its fetch, except while forge answers it. What the other network refuses fails the sync with its reason, as one where no program fills crosspond/forge-sync does, or one that speaks only the protocol's first version, which cannot tell what a repository is. It ends once the mirror is in step with the other repository, or with why its sync failed or was stopped.", example = crate::examples::sync)]
    Sync { local: String } = 1,
    #[tool_op(ends = at_once, description = "Compare mirror local's next page of refs with the proven page, up to the first name after which either side has more: push what changed with the pack it lacks, or go on to the next page. forge-sync books each page itself; any account, or a node an account claimed, may run one sooner.", example = crate::examples::compare)]
    Compare { local: String } = 2,
    #[tool_op(ends = at_once, description = "The live pack n cannot be built, for why: forge-sync tells the asking network and lets the pack go. Only the node that began it sends it.", example = crate::examples::unpackable)]
    Unpackable { n: u64, why: String } = 4,
    #[tool_op(ends = at_once, description = "What the network over mirror local's link answered forge-sync's Repo, Refs or Pack asked under ask. Only crosspond sends it, once the packet's ack lands; an answer to another ask than the sync's current one is ignored.", example = crate::examples::answered)]
    Answered {
        local: String,
        ask: u64,
        delivery: Delivery,
    } = 5,
    #[tool_op(ends = at_once, description = "How fetching a part of mirror local's pack ended. Only crosspond sends it, once the request ends; the end of another request than the sync's own is ignored.", example = crate::examples::carried)]
    Carried { local: String, carried: Carried } = 6,
    #[tool_op(ends = later, description = "Mirror repo of the network over link in local, a repository of this forge that forge-sync creates with the other's hash and head, owns and alone pushes to, with force and delete allowed so it follows the other exactly; its first sync starts now, and no later one starts by itself: whoever wants what was pushed there since sends Sync. The vote or forge-sync's holder. Refused if a mirror local exists, or this forge holds another account's repository of that name; a repository an ended mirror left is taken up again. What that network refuses fails the sync with its reason, as one where no program fills crosspond/forge-sync does, one that does not take that role from this network yet (crosspond's Port, which each network opens to the other first), or one that speaks only the protocol's first version, which cannot tell what a repository is; Mirrors shows it, and Sync tries again. The network that holds the repository must have placed forge-sync on a node, or the sync fails saying so. It ends as Sync does, with the end of that first sync.", example = crate::examples::mirror)]
    Mirror {
        local: String,
        link: LinkId,
        repo: String,
    } = 7,
    #[tool_op(ends = later, description = "Point mirror local at repo of the network over link instead, and sync it from there: refs the new repository lacks are deleted. A sync under way is stopped. The vote or forge-sync's holder, except while forge answers the mirror's sync. The sync fails if the new repository's hash is another: end the mirror and make one under another name. It ends as Sync does, with the end of the sync it starts.", example = crate::examples::repoint)]
    Repoint {
        local: String,
        link: LinkId,
        repo: String,
    } = 8,
    #[tool_op(ends = at_once, description = "End mirror local: a sync under way is stopped, forge-sync forgets the mirror, and its repository is archived with everything it holds. A later Mirror of the same name takes that repository up again. The vote or forge-sync's holder, except while forge answers the mirror's sync.", example = crate::examples::end)]
    End { local: String } = 9,
    #[tool_op(ends = at_once, description = "This node begins building the live pack n: it alone adds parts to it and ends it. Only a node forge-sync is placed on sends it, for a pack no node has begun, or whose node forge-sync is placed on no more.", example = crate::examples::begin)]
    Begin { n: u64 } = 10,
    #[tool_op(ends = at_once, description = "The next part of the live pack n, a pack of its own held here, whose objects build only on earlier parts, itself and what the asker has: forge-sync holds it, so the node may let its own custody go. Only the node that began the pack sends it.", example = crate::examples::part)]
    Part { n: u64, part: Code } = 11,
    #[tool_op(ends = at_once, description = "Every part of the live pack n is held: forge-sync offers them to the asking link and tells that network. Only the node that began it sends it.", example = crate::examples::built)]
    Built { n: u64 } = 12,
    #[tool_op(ends = at_once, description = "End what waits on a link that has closed: each mirror waiting for a pack from it fails with that reason, and each live pack asked over it is let go. crosspond sends it as the link closes, which forge-sync asks of it with each pack; any account, or a node an account claimed, may send it for a closed link, and it does a page a block until nothing waits.", example = crate::examples::closed)]
    Closed { link: LinkId } = 13,
    #[tool_op(ends = at_once, description = "Have forge take the next run of what mirror local's sync brought it: the entries of the part it holds, then the page's refs, as many as one run of forge's Receive has room for. forge-sync books each run itself, a block after the one before it; any account, or a node an account claimed, may run one sooner.", example = crate::examples::take)]
    Take { local: String } = 14,
    #[tool_op(ends = at_once, description = "Give up in forge the next page of what a stopped or failed sync of mirror local stored there without a ref. forge-sync books each page itself; any account, or a node an account claimed, may run one sooner. Does nothing once none is left, and while another sync of the mirror stores there: that one's end goes on with it.", example = crate::examples::unstage)]
    Unstage { local: String } = 15,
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
    #[tool_query(description = "Mirror local: the repository it mirrors, over which link, and where its sync stands; null for none.", example = crate::examples::one_mirror)]
    Mirror { local: String } = 0,
    #[ask(Reply::Mirrors(PageResponse<Mirror>))]
    #[tool_query(description = "A page of this forge's mirrors, by local name.", example = crate::examples::mirrors)]
    Mirrors { page: PageRequest } = 1,
    #[ask(Reply::Pack(Option<Pack>))]
    #[tool_query(description = "Pack n a linked network asked of this forge, while it is that link's live pack of its repository: its link, repository, wants and haves, and whether a node has begun or built it, with its parts; null for none, or once its asker let it go, a newer pack replaced it or it could not be built.", example = crate::examples::pack)]
    Pack { n: u64 } = 2,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Mirror(Option<Mirror>) = 3,
    Mirrors(PageResponse<Mirror>) = 4,
    Pack(Option<Pack>) = 5,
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
