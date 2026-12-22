//! The `forge-sync` program: this network mirrors a repository of a linked network's forge, walking
//! its proven refs and the mirror's a page at a time, each page pushed with one pack carried in parts;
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
    "Mirrors of linked networks' forge repositories: Mirror names a repository of the network over a link and the name of its mirror in this forge, which forge-sync creates with the other's hash and head and alone writes, and starts its first sync; Sync walks the other network's refs, as its chain proves them over crosspond's crosspond/forge-sync role, and the mirror's own side by side a page at a time, and pushes each page's changes with one pack of what it lacks, its parts fetched and staged one by one, deleting the refs the other network no longer has. Repoint gives a mirror another link or repository, End ends one. It answers the same for the networks that mirror this forge: what a repository is, a page of its refs, and one live pack per link and repository, built by forge-sync's halo and offered to that link alone until its asker lets it go."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(description = "Sync mirror local: ask what the other repository is, setting the mirror's head to its, then walk the other network's refs, as its chain proves them, and the mirror's own a page at a time in name order, push each page's changes with one pack of what it lacks, and delete the refs the other has no more. Anyone, while the mirror is idle or failed. The vote or forge-sync's holder restarts a sync that has not ended under a fresh ask, cancelling its fetch, except while forge answers it. Refused not_yet while crosspond has heard no version of crosspond/forge-sync on its link that tells what a repository is.", example = crate::examples::sync)]
    Sync { local: String } = 1,
    #[tool_op(description = "Compare mirror local's next page of refs with the proven page, up to the first name after which either side has more: push what changed with the pack it lacks, or go on to the next page. forge-sync books each page itself; anyone may run one sooner.", example = crate::examples::compare)]
    Compare { local: String } = 2,
    #[tool_op(description = "The live pack n cannot be built, for why: forge-sync tells the asking network and lets the pack go. Only the node that began it sends it.", example = crate::examples::unpackable)]
    Unpackable { n: u64, why: String } = 4,
    #[tool_op(description = "What the network over mirror local's link answered forge-sync's Repo, Refs or Pack asked under ask. Only crosspond sends it, once the packet's ack lands; an answer to another ask than the sync's current one is ignored.", example = crate::examples::answered)]
    Answered {
        local: String,
        ask: u64,
        delivery: Delivery,
    } = 5,
    #[tool_op(description = "How fetching a part of mirror local's pack ended. Only crosspond sends it, once the request ends; the end of another request than the sync's own is ignored.", example = crate::examples::carried)]
    Carried { local: String, carried: Carried } = 6,
    #[tool_op(description = "Mirror repo of the network over link in local, a repository of this forge that forge-sync creates with the other's hash and head, owns and alone pushes to, with force and delete allowed so it follows the other exactly; its first sync starts now. The vote or forge-sync's holder. Refused if a mirror local exists, or this forge holds another account's repository of that name; a repository an ended mirror left is taken up again. Refused not_yet while crosspond has heard no version of crosspond/forge-sync on the link that tells what a repository is.", example = crate::examples::mirror)]
    Mirror {
        local: String,
        link: LinkId,
        repo: String,
    } = 7,
    #[tool_op(description = "Point mirror local at repo of the network over link instead, and sync it from there: refs the new repository lacks are deleted. A sync under way is stopped. The vote or forge-sync's holder, except while forge answers the mirror's sync. The sync fails if the new repository's hash is another: end the mirror and make one under another name.", example = crate::examples::repoint)]
    Repoint {
        local: String,
        link: LinkId,
        repo: String,
    } = 8,
    #[tool_op(description = "End mirror local: a sync under way is stopped, forge-sync forgets the mirror, and its repository is archived with everything it holds. A later Mirror of the same name takes that repository up again. The vote or forge-sync's holder, except while forge answers the mirror's sync.", example = crate::examples::end)]
    End { local: String } = 9,
    #[tool_op(description = "This node begins building the live pack n: it alone adds parts to it and ends it. Only a node forge-sync is placed on sends it, for a pack no node has begun, or whose node forge-sync is placed on no more.", example = crate::examples::begin)]
    Begin { n: u64 } = 10,
    #[tool_op(description = "The next part of the live pack n, a pack of its own held here, whose objects build only on earlier parts, itself and what the asker has: forge-sync holds it, so the node may let its own custody go. Only the node that began the pack sends it.", example = crate::examples::part)]
    Part { n: u64, part: Code } = 11,
    #[tool_op(description = "Every part of the live pack n is held: forge-sync offers them to the asking link and tells that network. Only the node that began it sends it.", example = crate::examples::built)]
    Built { n: u64 } = 12,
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

pub fn describe(op: &Op) -> describe::Description {
    let title = match op {
        Op::Mirror { local, link, repo } => format!("Mirror {repo} of link {link} in {local}"),
        Op::Repoint { local, link, repo } => {
            format!("Point mirror {local} at {repo} of link {link}")
        }
        Op::End { local } => format!("End mirror {local}"),
        Op::Sync { local } => format!("Sync mirror {local}"),
        Op::Compare { local } => format!("Compare a page of mirror {local}'s refs"),
        Op::Begin { n } => format!("Begin building pack {n}"),
        Op::Part { n, .. } => format!("Add a part to pack {n}"),
        Op::Built { n } => format!("Pack {n} is built"),
        Op::Unpackable { n, .. } => format!("Pack {n} cannot be built"),
        Op::Answered { local, .. } => format!("Answer to mirror {local}"),
        Op::Carried { local, .. } => format!("Part of mirror {local}'s pack fetched"),
    };
    describe::Description {
        title,
        fields: Vec::new(),
    }
}
