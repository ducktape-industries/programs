//! The `forge-sync` program: this network mirrors a repository of a linked network's forge, walking
//! its proven refs and the mirror's a page at a time, each page pushed with one pack carried once;
//! and it builds the same packs for the networks that mirror its own (README: a sync's states).
mod examples;
mod program;
mod rules;
mod state;
#[cfg(test)]
mod tests;

pub use ::program::AccountNumber;
pub use abi::{BlobId, HashKind};
pub use crosspond_contract::{Carried, Delivery, LinkId};
pub use forge_sync_protocol::{Code, Ref};
pub use program::ForgeSync;
pub use state::{OPEN, PACKS};
pub use store::{PageRequest, PageResponse};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub const PROGRAM: &str = "ducktape-industries/forge-sync";

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Mirror {
    pub local: String,
    pub link: LinkId,
    pub repo: String,
    pub hash: HashKind,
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
    Reading {
        ask: u64,
        after: Option<String>,
    } = 1,
    Stepping {
        after: Option<String>,
        bound: Option<String>,
    } = 2,
    Packing {
        ask: u64,
        n: Option<u64>,
        ahead: Ahead,
    } = 3,
    Fetching {
        pack: Code,
        request: Option<u64>,
        ahead: Ahead,
    } = 4,
    Landing {
        ahead: Ahead,
    } = 5,
    Failed {
        why: String,
    } = 6,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Pack {
    pub n: u64,
    pub link: LinkId,
    pub ask: u64,
    pub repo: String,
    pub wants: Vec<String>,
    pub haves: Vec<String>,
    pub state: Packing,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Packing {
    Open = 0,
    Built { pack: Code } = 1,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Mirrors of linked networks' forge repositories: Mirror names a repository of the network over a link and the repository of this forge that mirrors it, which forge-sync creates and alone writes; Sync walks the other network's refs, as its chain proves them over crosspond's crosspond/forge-sync role, and the mirror's own side by side a page at a time, and pushes each page's changes with one pack of what it lacks, fetched once by crosspond's Request, deleting the refs the other network no longer has. It answers the same for the networks that mirror this forge: a page of refs after a name from forge, and one live pack per link and repository, built by forge-sync's halo and offered to that link alone."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(description = "Mirror repo of the network over link in local, a repository of this forge that forge-sync creates now with hash (the other repository's: sha1 or sha256), owns and alone pushes to, with force and delete allowed so it follows the other exactly. The vote or forge-sync's holder; refused if local exists already.", example = crate::examples::mirror)]
    Mirror {
        local: String,
        link: LinkId,
        repo: String,
        hash: HashKind,
    } = 0,
    #[tool_op(description = "Sync mirror local: walk the other network's refs, as its chain proves them, and the mirror's own a page at a time in name order, push each page's changes with one pack of what it lacks, and delete the refs the other has no more. Anyone, while the mirror is idle or failed. The vote or forge-sync's holder restarts a sync that has not ended under a fresh ask, cancelling its fetch, except while forge answers its push. Refused not_yet while crosspond has heard no version of crosspond/forge-sync on its link.", example = crate::examples::sync)]
    Sync { local: String } = 1,
    #[tool_op(description = "Compare mirror local's next page of refs with the proven page, up to the first name after which either side has more: push what changed with the pack it lacks, or go on to the next page. forge-sync books each page itself; anyone may run one sooner.", example = crate::examples::compare)]
    Compare { local: String } = 2,
    #[tool_op(description = "The live pack n is built and held here: forge-sync offers it to the asking link and tells that network. Only a node forge-sync is placed on sends it.", example = crate::examples::built)]
    Built { n: u64, pack: Code } = 3,
    #[tool_op(description = "The live pack n cannot be built, for why: forge-sync tells the asking network and lets the pack go. Only a node forge-sync is placed on sends it.", example = crate::examples::unpackable)]
    Unpackable { n: u64, why: String } = 4,
    #[tool_op(description = "What the network over mirror local's link answered forge-sync's Refs or Pack asked under ask. Only crosspond sends it, once the packet's ack lands; an answer to another ask than the sync's current one is ignored.", example = crate::examples::answered)]
    Answered {
        local: String,
        ask: u64,
        delivery: Delivery,
    } = 5,
    #[tool_op(description = "How fetching mirror local's pack ended. Only crosspond sends it, once the request ends; the end of another request than the sync's own is ignored.", example = crate::examples::carried)]
    Carried { local: String, carried: Carried } = 6,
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
#[ask(ForgeSync)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Mirror(Option<Mirror>))]
    #[reads(state::MIRRORS)]
    #[tool_query(description = "Mirror local: the repository it mirrors, over which link, and where its sync stands; null for none.", example = crate::examples::one_mirror)]
    Mirror { local: String } = 0,
    #[ask(Reply::Mirrors(PageResponse<Mirror>))]
    #[reads(state::MIRRORS)]
    #[tool_query(description = "A page of this forge's mirrors, by local name.", example = crate::examples::mirrors)]
    Mirrors { page: PageRequest } = 1,
    #[ask(Reply::Pack(Option<Pack>))]
    #[reads(state::PACKS)]
    #[tool_query(description = "Pack n a linked network asked of this forge, while it is that link's live pack of its repository: its link, repository, wants and haves, and whether it is built; null for none, or once a newer pack replaced it or it could not be built.", example = crate::examples::pack)]
    Pack { n: u64 } = 2,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Mirror(Option<Mirror>),
    Mirrors(PageResponse<Mirror>),
    Pack(Option<Pack>),
}

pub fn describe(op: &Op) -> describe::Description {
    let title = match op {
        Op::Mirror {
            local, link, repo, ..
        } => format!("Mirror {repo} of link {link} in {local}"),
        Op::Sync { local } => format!("Sync mirror {local}"),
        Op::Compare { local } => format!("Compare a page of mirror {local}'s refs"),
        Op::Built { n, .. } => format!("Pack {n} is built"),
        Op::Unpackable { n, .. } => format!("Pack {n} cannot be built"),
        Op::Answered { local, .. } => format!("Answer to mirror {local}"),
        Op::Carried { local, .. } => format!("Pack of mirror {local} fetched"),
    };
    describe::Description {
        title,
        fields: Vec::new(),
    }
}
