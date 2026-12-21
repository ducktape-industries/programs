//! The `release` program: a network publishes prebuilt program, view and core releases in named
//! channels, and the networks that follow a channel take each release, fetch its bytes once and
//! apply it themselves or ring the account they named (README: the release's state machine).
mod examples;
mod program;
mod rules;
mod state;
#[cfg(test)]
mod tests;

pub use ::program::{AccountNumber, ProgramId};
pub use abi::BlobId;
pub use crosspond_contract::{Carried, Delivery, LinkId};
pub use program::Release;
pub use release_protocol::{Code, Params, Platform, Released, What};
pub use store::{PageRequest, PageResponse};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub const PROGRAM: &str = "ducktape-industries/release";

pub const OBJECT: &str = "arrival";

/// A release this network published: by whom (null for the vote), what it replaced, and whether it was replaced.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Published {
    pub released: Released,
    pub by: Option<AccountNumber>,
    pub height: u64,
    pub replaced: Option<u64>,
    pub superseded: bool,
}

/// A channel of another network this network follows, and what it does with each release.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Follow {
    pub link: LinkId,
    pub channel: String,
    pub auto: bool,
    pub ring: Option<AccountNumber>,
    pub state: Following,
}

/// How far following a channel has come.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Following {
    /// Asked the other network to send the channel's releases.
    Asking,
    /// The other network sends the channel's releases.
    Following,
    /// The other network refused, for this reason.
    Refused { why: String },
}

/// One blob a release names, and how fetching it stands.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Fetch {
    pub code: Code,
    pub request: Option<u64>,
    pub held: bool,
}

/// A release that reached this network, and where it stands.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Arrival {
    pub n: u64,
    pub link: LinkId,
    pub released: Released,
    pub height: u64,
    pub fetches: Vec<Fetch>,
    pub state: State,
    pub revision: u64,
}

/// The newest arrival of a program, view or core, whether it waits for a go and whether the asker gives it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Newest {
    pub arrival: Arrival,
    pub waits_for_go: bool,
    pub gives_go: bool,
}

/// Where an arrived release stands.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum State {
    /// Taken, its bytes not asked for: auto-apply is off and its account has not said go.
    Announced,
    /// Its bytes are asked for.
    Requesting,
    /// Its bytes are held here.
    Held,
    /// programs scheduled its Set to land at this height.
    Scheduled { at: u64 },
    /// programs refused its Set, for this reason.
    SetRefused { why: String },
    /// Its bytes are held and its account applies it: a Set, or for core a validators' vote.
    ReadyToSet,
    /// Fetching its bytes failed, for this reason.
    Failed { why: String },
    /// Its account withdrew the request for its bytes.
    Withdrawn,
    /// A newer release of the same program, view or core arrived from its source.
    Superseded,
    /// Its bytes are held and its account reviews it first, as why says: it reads the live code's old bytes otherwise, or a program it calls runs another interface here; over is the live code it was held against, which a go sets it over.
    Review { why: String, over: BlobId },
}

/// What a code's release said: its channel, number, note, source and tag.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Note {
    pub channel: String,
    pub n: u64,
    pub note: String,
    pub source: Option<String>,
    pub tag: Option<String>,
}

/// Where a program, view or core takes its releases from.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Source {
    pub subject: String,
    pub link: LinkId,
    pub channel: String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Release channels between linked networks: a network publishes prebuilt program, view and core releases in named channels, metadata only, and each network that follows a channel takes its releases over crosspond's crosspond/release role, fetches each one's bytes once by crosspond's Request, and with auto on, or once its account says go, Sets a program or view itself (live params kept); a program release whose interface reads the live code's old bytes otherwise is not Set but rung to that account for review, and a core release is fetched and handed to that account for its validators' vote."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(description = "Publish a release in channel: what is a program's or a view's held code (its sha256 id and length; params says whether your own Set of it changed the program's params) or a core build's binaries, note what it changes in plain words, source the duck:// address of the commit it was built from, tag a forge tag you made. It becomes the channel's newest release of that program, view or core, and is offered and told to each following network a page a block. The vote, or for a program or view the holder of its name, for core the holder of release's; refused for code not held at that length or for the code the channel's newest release already carries. Returns its number in the channel.", returns = u64, example = crate::examples::publish)]
    Publish {
        channel: String,
        what: What,
        note: String,
        source: Option<String>,
        tag: Option<String>,
    } = 0,
    #[tool_op(description = "Follow channel of the network over link: release asks that network's release to send it, and takes follows and releases only through crosspond/release there, never from a plain Send. auto: fetch and Set each program or view release at once (live params kept), save one held for review; off, ring is told and says go. ring: the account told of each release. The vote or release's holder; refused not_yet while crosspond has heard no version of the release protocol on link.", example = crate::examples::follow)]
    Follow {
        link: LinkId,
        channel: String,
        auto: bool,
        ring: Option<AccountNumber>,
    } = 1,
    #[tool_op(description = "Stop following channel over link: the other network is asked to stop, and each program, view or core whose source it was takes its next release from whichever followed channel sends one first. The vote or release's holder.", example = crate::examples::unfollow)]
    Unfollow { link: LinkId, channel: String } = 2,
    #[tool_op(description = "Change whether a followed channel's releases apply themselves (auto) and which account is told (ring). The vote or release's holder.", example = crate::examples::settings)]
    Settings {
        link: LinkId,
        channel: String,
        auto: bool,
        ring: Option<AccountNumber>,
    } = 3,
    #[tool_op(description = "Take the releases of subject (program:<name>, view:<name> or core) from channel over link alone; another followed channel's release of it ends NotSource. The vote or release's holder.", example = crate::examples::source)]
    Source {
        subject: String,
        link: LinkId,
        channel: String,
    } = 4,
    #[tool_op(description = "Apply arrived release arrival as auto-apply would: one it announced with auto off, or whose fetch failed or was withdrawn, has its bytes fetched by a new request and is then Set unless it is held for review; one held for review (Review) is Set as it is, the go being the review's answer. The account its channel rings, or the vote or release's holder.", example = crate::examples::go)]
    Go { arrival: u64 } = 5,
    #[tool_op(description = "Withdraw the requests for arrived release arrival's bytes while they are fetched. The account its channel rings, or the vote or release's holder.", example = crate::examples::withdraw)]
    Withdraw { arrival: u64 } = 6,
    #[tool_op(description = "Offer and tell published release n of channel to the next page of the networks that follow it, from where the last page ended, and book the page after it; nothing once every follower has it or a newer release replaced it. release books each page itself; anyone may run one sooner.", example = crate::examples::send)]
    Send { channel: String, n: u64 } = 7,
    #[tool_op(description = "Offer and tell the next page of channel's newest releases to the network over link that began to follow it, from where the last page ended, and book the page after it; nothing once it has them all or stopped following. release books each page itself; anyone may run one sooner.", example = crate::examples::catch_up)]
    CatchUp { channel: String, link: LinkId } = 8,
    #[tool_op(description = "What the network over link answered release's ask about channel: whether it follows. Only crosspond sends it, once the packet's ack lands.", example = crate::examples::answered)]
    Answered {
        link: LinkId,
        channel: String,
        delivery: Delivery,
    } = 9,
    #[tool_op(description = "How fetching one blob of arrived release arrival ended. Only crosspond sends it, once the request ends.", example = crate::examples::carried)]
    Carried { arrival: u64, carried: Carried } = 10,
    #[tool_op(description = "Update all: say go, as Go does, to the newest arrival of each program, view or core on one page of subjects after after, in Latest's order, that waits for a go (announced, failed or withdrawn) and whose go the sender may give; the rest (held for review, being fetched or applied, or another account's to answer) are passed over. Returns the subject to resume after, null once the last page is done.", returns = Option<String>, example = crate::examples::go_latest)]
    GoLatest { after: Option<String> } = 11,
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
#[ask(Release)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Published(PageResponse<Published>))]
    #[reads(state::PUBLISHED)]
    #[tool_query(description = "A page of channel's published releases, oldest first.", example = crate::examples::published)]
    Published { channel: String, page: PageRequest } = 0,
    #[ask(Reply::Release(Option<Published>))]
    #[reads(state::PUBLISHED)]
    #[tool_query(description = "Release n of channel as this network published it; null for none.", example = crate::examples::release)]
    Release { channel: String, n: u64 } = 1,
    #[ask(Reply::Subscribers(PageResponse<LinkId>))]
    #[reads(state::SUBSCRIBERS)]
    #[tool_query(description = "A page of the links that follow channel here.", example = crate::examples::subscribers)]
    Subscribers { channel: String, page: PageRequest } = 2,
    #[ask(Reply::Follows(PageResponse<Follow>))]
    #[reads(state::FOLLOWS)]
    #[tool_query(description = "A page of the channels this network follows, each with its auto, ring account and state.", example = crate::examples::follows)]
    Follows { page: PageRequest } = 3,
    #[ask(Reply::Sources(PageResponse<Source>))]
    #[reads(state::SOURCES)]
    #[tool_query(description = "A page of where each program, view or core takes its releases from.", example = crate::examples::sources)]
    Sources { page: PageRequest } = 4,
    #[ask(Reply::Arrival(Option<Arrival>))]
    #[reads(state::ARRIVALS)]
    #[tool_query(description = "Arrived release n: the release, its fetches and where it stands; null for none.", example = crate::examples::arrival)]
    Arrival { n: u64 } = 5,
    #[ask(Reply::Arrivals(PageResponse<Arrival>))]
    #[reads(state::ARRIVALS)]
    #[tool_query(description = "A page of the releases that arrived here, oldest first.", example = crate::examples::arrivals)]
    Arrivals { page: PageRequest } = 6,
    #[ask(Reply::Notes(Vec<Option<Note>>))]
    #[reads(state::NOTES)]
    #[tool_query(description = "For each code asked, in order, the note of the release that carried it, published here or arrived and held; null for none.", example = crate::examples::notes)]
    Notes { codes: Vec<BlobId> } = 7,
    #[ask(Reply::Latest(PageResponse<Newest>))]
    #[reads(state::LATEST, state::ARRIVALS, state::FOLLOWS)]
    #[tool_query(description = "A page of the newest arrival of each program, view or core, by subject (program:<name>, view:<name>, core): where the update each one has stands, whether it waits for a go (GoLatest applies it) and whether asker gives that go (its ring account or an account release's holder lists).", example = crate::examples::latest)]
    Latest {
        page: PageRequest,
        asker: Option<AccountNumber>,
    } = 8,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Published(PageResponse<Published>),
    Release(Option<Published>),
    Subscribers(PageResponse<LinkId>),
    Follows(PageResponse<Follow>),
    Sources(PageResponse<Source>),
    Arrival(Option<Arrival>),
    Arrivals(PageResponse<Arrival>),
    Notes(Vec<Option<Note>>),
    Latest(PageResponse<Newest>),
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::Publish {
            channel,
            what,
            note,
            ..
        } => (
            format!("Publish {} in {channel}", what.subject()),
            vec![field("note", Value::text(note.clone()))],
        ),
        Op::Follow { link, channel, .. } => {
            (format!("Follow {channel} over link {link}"), Vec::new())
        }
        Op::Unfollow { link, channel } => (
            format!("Stop following {channel} over link {link}"),
            Vec::new(),
        ),
        Op::Settings { channel, auto, .. } => (
            format!("Apply {channel}'s releases by themselves: {auto}"),
            Vec::new(),
        ),
        Op::Source {
            subject, channel, ..
        } => (format!("Take {subject} from {channel}"), Vec::new()),
        Op::Go { arrival } => (format!("Apply arrived release {arrival}"), Vec::new()),
        Op::Withdraw { arrival } => (format!("Withdraw arrived release {arrival}"), Vec::new()),
        Op::Send { channel, n } => (format!("Send release {n} of {channel}"), Vec::new()),
        Op::CatchUp { channel, link } => (
            format!("Send {channel}'s releases to link {link}"),
            Vec::new(),
        ),
        Op::Answered { channel, .. } => (format!("Answer about {channel}"), Vec::new()),
        Op::Carried { arrival, .. } => (format!("Bytes of arrived release {arrival}"), Vec::new()),
        Op::GoLatest { .. } => ("Apply every update waiting for a go".to_owned(), Vec::new()),
    };
    describe::Description { title, fields }
}
