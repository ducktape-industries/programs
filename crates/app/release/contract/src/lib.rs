//! The `release` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
pub mod examples;

use std::collections::BTreeSet;

pub use ::program::{AccountNumber, ProgramId};
pub use abi::BlobId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use crosspond_contract::{Carried, Delivery, LinkId, NetworkId};
pub use release_protocol::{Checksum, Code, Issued, Params, Platform, Released, What};
pub use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "ducktape-industries/release";

pub const CODES_AT_ONCE: usize = crosspond_contract::MAX_PAGE as usize;

pub const ROLE: &str = <release_protocol::Op as protocol::Protocol>::ROLE;
pub const STABLE: &str = "stable";

pub const OBJECT: &str = "arrival";
pub const UPDATES: &str = "updates";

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
    /// The link closed, so nothing comes: unfollow it, and follow the channel over the link that replaced it.
    LinkClosed,
}

/// What a following network made of a release it was told of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Took {
    /// Taken: that network acts on it.
    Announced,
    /// Its code runs there already or is being fetched or applied, or a newer release of the app came before it.
    AlreadyHave,
    /// That network takes this program's code from another channel.
    NotSource,
    /// That network runs no such program or view.
    NotRunning,
}

impl From<release_protocol::Arrival> for Took {
    fn from(answered: release_protocol::Arrival) -> Took {
        match answered {
            release_protocol::Arrival::Announced => Took::Announced,
            release_protocol::Arrival::AlreadyHave => Took::AlreadyHave,
            release_protocol::Arrival::NotSource => Took::NotSource,
            release_protocol::Arrival::NotRunning => Took::NotRunning,
        }
    }
}

/// What a following network last answered to a release of one program, view, core or web app: what it made of it, or why it refused.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Answered {
    pub link: LinkId,
    pub subject: String,
    pub n: u64,
    pub height: u64,
    pub taken: Result<Took, String>,
}

/// What a followed channel brings next, gathered until every release of it is here and its publisher
/// said that they go together: the validators are then asked for one vote for all of it. says is the
/// publisher's newest such word, null while it may send more.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Coming {
    pub link: LinkId,
    pub channel: String,
    /// The arrivals still being fetched or judged.
    pub on_the_way: BTreeSet<u64>,
    /// The arrivals that wait for the vote.
    pub waiting: BTreeSet<u64>,
    pub says: Option<String>,
    /// The arrivals the validators were last asked for.
    pub asked: BTreeSet<u64>,
    /// Why they could not be asked.
    pub refused: Option<String>,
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

/// The newest arrival of a program, view, core or web app, whether it waits for a go and whether the asker gives it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Newest {
    pub arrival: Arrival,
    pub waits_for_go: bool,
    pub gives_go: bool,
}

/// Where an arrived release stands.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum State {
    /// A core or web app release taken with auto-apply off, its bytes not asked for until its account says go.
    Announced,
    /// Its bytes are asked for.
    Requesting,
    /// Its bytes are held here, and release judges it in the next block.
    Held,
    /// programs scheduled its Set to land at this height.
    Scheduled { at: u64 },
    /// It could not be judged here, or programs refused its Set, for this reason.
    SetRefused { why: String },
    /// Its bytes are held and it waits for a person: a Set of theirs, or for core or the web app a validators' vote.
    ReadyToSet,
    /// Fetching its bytes failed, for this reason.
    Failed { why: String },
    /// Its account withdrew the request for its bytes.
    Withdrawn,
    /// A newer release of the same subject arrived from its source.
    Superseded,
    /// Its bytes are held and its account reviews it first, as why says: it reads the live code's old bytes otherwise, or a program it calls runs another interface here, or it needs newer rules than this network runs; over is the code it was held against, the one that runs where its Set would land, which a go sets it over.
    Review { why: String, over: BlobId },
    /// Its code runs, or for core or the web app the validators' vote took it up.
    Landed,
    /// Its Set ended without landing, for this reason: the kernel refused it, or it was cancelled or overruled.
    NotLanded { why: String },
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

/// What the network an app's releases come from says of a code that runs here or is about to.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Origin {
    /// It released the code, last as these releases, one for each of its channels that carried it.
    Released(Vec<Issued>),
    /// It never released the code, so nothing says which of it and a release is newer.
    Never,
    /// It could not be asked or did not say, for this reason.
    Unsaid { why: String },
}

/// Where a program, view, core or web app takes its releases from.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Source {
    pub subject: String,
    pub link: LinkId,
    pub channel: String,
}

pub use op::Op;

#[allow(deprecated)]
pub mod op {
    use super::*;

    #[derive(
        Clone,
        Debug,
        PartialEq,
        Eq,
        BorshSerialize,
        BorshDeserialize,
        BorshSchema,
        ::program::Described,
    )]
    #[tool_about(
        "Use it to take apps and their updates from another network (FollowNetwork, or Follow over a link, with auto for updates that go in by themselves: the guide's ## Turning updates on has the one vote that takes, link and all), to see what came (Latest), to take none any more (UnfollowNetwork), and to share your own apps with the networks that follow this one (Publish). Release channels between linked networks: a network publishes prebuilt program, view, core and web app releases in named channels, metadata only, and each network that follows a channel takes its releases over crosspond's crosspond/release role and fetches each one's bytes once by crosspond's Request. With auto off, as a follow starts, they wait for a person, who Sets them with their own right. With auto on release Sets a program or view itself (live params kept), by the right the validators' vote gave its account (programs LetUpdate) and which it gives back as no channel is auto any more; a program release whose interface reads the live code's old bytes otherwise is not Set but rung to the channel's account for review, and a core or web app release is handed to that account for its validators' vote. Whoever puts a release's code up, release hears from programs and valset that it landed and moves its arrival."
    )]
    #[borsh(use_discriminant = true)]
    #[repr(u8)]
    pub enum Op {
        #[tool_op(ends = at_once, description = "Publish a release in channel, which carries every app this network shares and is named after none of them: a network follows a channel and takes what is published there, so a release in one nobody follows reaches nobody. stable is the one everybody is meant to follow (Subscribers says who follows a channel). what is a program's or a view's held code (its sha256 id; its len is written as the length held here, so 0 does; params says whether your own Set of it changed the program's params) or a core build's binaries or the archive of the web app its nodes serve (a blob of kind web), note what it changes in plain words, source the duck:// address of the commit it was built from, tag a forge tag you made. A checksum is issued with it, over its files, this network, its validators now and source, and goes with it (Checksums reads it). It becomes the channel's newest release of that program, view, core or web app, and each following network is offered and told it, one that still has an answer to give once it gave that. The vote, or for a program or view the holder of its name, for core and the web app the holder of release's; refused for code not held here, or for the code the channel's newest release already carries with another note, params, source or tag, or while release, just updated itself, still reads how far each follower was told. The same release sent twice is published once. Returns its number in the channel.", returns = u64, example = crate::examples::publish)]
        Publish {
            channel: String,
            what: What,
            note: String,
            source: Option<String>,
            tag: Option<String>,
        } = 0,
        #[tool_op(ends = later, description = "Follow channel (stable where the publisher names no other) of the network over link: release asks that network's release to send it, and takes follows and releases only through crosspond/release there, never from a plain Send. Each program or view release is fetched as it comes. auto: Set each at once (live params kept), save one held for review, which needs the vote to let release's account update what runs (programs LetUpdate); off, the validators are asked for one vote for all that came once its publisher said that it goes together (Bundle), and a channel that is automatic already stays so (Settings turns it off). Updates that go in by themselves take two votes, this one and then LetUpdate { account: <release's account>, may: true } of programs: whoever votes is asked for the second as the first counts, and sent without the vote this op's refusal ends with the request for it, ready to send. ring: the account told of what waits and what stopped, null for nobody. The vote or release's holder; the vote alone where auto turns a channel automatic, since what it sends is then installed with nobody here looking. Follows then says what became of it: following, or refused with that network's reason, as one where no program fills crosspond/release refuses it.", example = crate::examples::follow)]
        Follow {
            link: LinkId,
            channel: String,
            auto: bool,
            ring: Option<AccountNumber>,
        } = 1,
        #[tool_op(ends = at_once, description = "Stop following channel over link: the other network is asked to stop, and each program, view, core or web app whose source it was takes its next release from whichever followed channel sends one first. Over a closed link it ends here alone. A channel not followed is left as it is. The vote or release's holder.", example = crate::examples::unfollow)]
        Unfollow { link: LinkId, channel: String } = 2,
        #[tool_op(ends = at_once, description = "Set both of a followed channel's settings at once (SettingsEdit changes one and leaves the other): whether a followed channel's releases apply themselves (auto) and which account is told (ring). auto on applies releases from then on, and only while the vote lets release's account update what runs, which is a second vote (LetUpdate { account: <release's account>, may: true } of programs, after this one): whoever votes is asked for it as this one counts, and sent without the vote this op's refusal ends with the request for it, ready to send; as the last auto channel is turned off or unfollowed, release gives that right back. The vote or release's holder; the vote alone to turn auto on.", example = crate::examples::settings)]
        Settings {
            link: LinkId,
            channel: String,
            auto: bool,
            ring: Option<AccountNumber>,
        } = 3,
        #[tool_op(ends = at_once, description = "Take the releases of subject (program:<name>, view:<name>, core or web) from channel over link alone; another followed channel's release of it ends NotSource. When that moves the subject, the channel is asked to send its newest releases again. The vote or release's holder.", example = crate::examples::source)]
        Source {
            subject: String,
            link: LinkId,
            channel: String,
        } = 4,
        #[tool_op(ends = later, description = "Apply arrived release arrival as auto-apply would, where release may Set its name itself: its channel is auto and the vote let release's account update what runs (programs LetUpdate). Else it is left ready for the validators' vote. One announced, or whose fetch failed or was withdrawn, has its bytes fetched by a new request first; one whose Set programs refused or that did not land, or that was ready before release might Set its name itself, is judged and Set again from the bytes held; one that has its bytes and waits only to hear which release the code it replaces is goes in without hearing it; one held for review (Review) is Set as it is, the go being the review's answer, save one that needs newer rules, whose go is refused: it is judged again by itself as the validators begin them. One whose bytes arrived and are judged in the next block (Held) keeps the go for that. One told to go already takes a second go as said and does nothing more: both end as it does. One that landed is done. The account its channel rings, or the vote or release's holder.", example = crate::examples::go)]
        Go { arrival: u64 } = 5,
        #[tool_op(ends = at_once, description = "Withdraw the requests for arrived release arrival's bytes while they are fetched; one withdrawn already stays so. The account its channel rings, or the vote or release's holder.", example = crate::examples::withdraw)]
        Withdraw { arrival: u64 } = 6,
        #[tool_op(ends = at_once, description = "Tell the next of the networks that follow channel, those not told as far as its release n and with no answer still to give, a page of what it carries that they were not told yet, each release with its bytes offered, and book the run after it; nothing once none of them is left. release books each run itself; any account may send one sooner.", example = crate::examples::send)]
        Send { channel: String, n: u64 } = 7,
        #[tool_op(ends = at_once, description = "Tell the network over link the next page of what channel carries that it was not told yet, in the order it was published, each release with its bytes offered; nothing while it has not answered the page before, or once it was told all or follows no more. release books each page itself as the one before is answered; any account may send one sooner.", example = crate::examples::catch_up)]
        CatchUp { channel: String, link: LinkId } = 8,
        #[tool_op(ends = at_once, description = "What the network over link answered release's ask about channel: whether it follows. Only crosspond sends it, once the packet's ack lands.", example = crate::examples::answered)]
        Answered {
            link: LinkId,
            channel: String,
            delivery: Delivery,
        } = 9,
        #[tool_op(ends = at_once, description = "How fetching one blob of arrived release arrival ended. Only crosspond sends it, once the request ends.", example = crate::examples::carried)]
        Carried { arrival: u64, carried: Carried } = 10,
        #[tool_op(ends = later, description = "Update all: say go, as Go does, to the newest arrival of each program, view, core or web app on one page of subjects after after, in Latest's order, that waits for a go (announced, failed, withdrawn, its Set refused or not landed, or ready where release may Set its name itself) and whose go the sender may give; one whose bytes are judged in the next block (Held) takes the go there; those told to go already are left to it, and this ends with them too; the rest (held for review, being fetched with no go, landed, or another account's to answer) are passed over. Returns the subject to resume after, null once the last page is done.", returns = Option<String>, example = crate::examples::go_latest)]
        GoLatest { after: Option<String> } = 11,
        #[deprecated(
            note = "release hears from programs and valset itself as an arrival's code is scheduled, lands or ends, so nothing needs to ask it to look"
        )]
        #[tool_op(
            ends = at_once,
            description = "Read again from programs or valset where arrived release arrival stands: Landed once its code runs, Scheduled while a change to its code waits, ready again where neither holds any more. Release hears all of that by itself. Any account; nothing while the arrival is being fetched or Set, or once it ended."
        )]
        Settle { arrival: u64 } = 12,
        #[tool_op(ends = at_once, description = "What the network over link made of release n of channel, kept as its Answers; the last answer of a page has it told what else the channel carries by then. Only crosspond sends it, once the packet's ack lands or the packet can no longer be delivered.", example = crate::examples::taken)]
        Taken {
            channel: String,
            link: LinkId,
            n: u64,
            delivery: Delivery,
        } = 13,
        #[deprecated(
            note = "release schedules with programs' ScheduleAfter and hears at the subscriptions role how each Set ends"
        )]
        #[tool_op(
            ends = at_once,
            description = "How the Set of arrived release arrival ended, for one scheduled with programs' ScheduleTold: it landed, or why not. Only programs sends it, once the Set ended."
        )]
        SetEnded {
            arrival: u64,
            ended: programs_contract::ChangeEnded,
        } = 14,
        #[tool_op(
            ends = at_once,
            description = "What programs announced of a change to a name, or valset of the web app or the core the vote took up: the arrival whose code it is moves with it, and the arrivals held for review because of a program that changed, or for newer rules as those begin, are judged again. Only the subscriptions role sends it."
        )]
        Announced(subscriptions_contract::Announcement) = 15,
        #[tool_op(
            ends = at_once,
            description = "Release's own next step for arrived release arrival once its bytes are held, or as a program it was held for review over changes, or newer rules it was held for begin: judge it against what runs where its Set would land, and Set it or leave it for a person. release books each with the scheduler for the next block, in a run of its own; one that is refused ends the arrival SetRefused with the reason (JudgeRefused). Only release sends it.",
            example = crate::examples::judge
        )]
        Judge { arrival: u64 } = 16,
        #[tool_op(
            ends = at_once,
            description = "From the scheduler only, right after a Judge of arrived release arrival was refused: ends the arrival SetRefused with why, unless something else moved it on since.",
            example = crate::examples::judge_refused
        )]
        JudgeRefused {
            arrival: u64,
            refused: scheduler_contract::RunRefused,
        } = 17,
        #[tool_op(
            ends = at_once,
            description = "Release begins to hear what programs and valset announce at the subscriptions role, and reads where each newest arrival after after stands, a page a run, since it heard nothing of them before. release books it as it finds that another program fills one of the three roles, so a refusal of it, which the scheduler keeps with its reason, holds up no op of release, and the next op books it again. Only release sends it.",
            example = crate::examples::hear
        )]
        Hear { after: Option<String> } = 18,
        #[tool_op(
            ends = at_once,
            description = "What the network release arrival came from says of code, which runs here or is about to: which release of each of its channels it is, or that it never released it. Only crosspond sends it, once the packet's ack lands or the packet can no longer be delivered.",
            example = crate::examples::origin_told
        )]
        OriginTold {
            arrival: u64,
            code: BlobId,
            delivery: Delivery,
        } = 19,
        #[tool_op(
            ends = at_once,
            description = "The next page of what release's rows from earlier builds need. An upgrade starts it and release books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Any account."
        )]
        CarryOn = 20,
        #[tool_op(
            ends = at_once,
            description = "Say that what channel carries now goes together and that no more of it is on its way, with note, what the releases since the last such word bring in plain words: each following network then asks its validators for one vote for the update, as every release of it has arrived there, and says every word that came for what the update holds, so note names what it is about. Say it after the last Publish, also of a single release: until then a follower fetches what came and asks nobody. Said again with nothing new published and the same note, it is done already. Whoever published the channel's newest release, or the vote or release's holder; refused not_found where the channel carries nothing, and wrong_state while release, just updated itself, still reads how far each follower was told.",
            example = crate::examples::bundle
        )]
        Bundle { channel: String, note: String } = 21,
        #[tool_op(
            ends = at_once,
            description = "Tell the next of the networks that follow channel, those with no answer still to give, a page of what it carries that they were not told yet, the word that it goes together last, and book the run after it; nothing once none of them is left. release books each run itself; any account may send one sooner.",
            example = crate::examples::send_bundle
        )]
        SendBundle { channel: String } = 22,
        #[tool_op(
            ends = at_once,
            description = "Release's own next step once everything a followed channel brings is here and goes together: compose one update of what waits and fits, and have valset ask the validators for their votes for it. release books it with the scheduler for the next block, in a run of its own; one that is refused is kept with the reason (NotAsked). Only release sends it.",
            example = crate::examples::ask_for_votes
        )]
        AskForVotes { link: LinkId, channel: String } = 23,
        #[tool_op(
            ends = at_once,
            description = "From the scheduler only, right after an AskForVotes for channel over link was refused: keeps why, for whoever reads Coming.",
            example = crate::examples::not_asked
        )]
        NotAsked {
            link: LinkId,
            channel: String,
            refused: scheduler_contract::RunRefused,
        } = 24,
        #[tool_op(ends = at_once, description = "Change one of a followed channel's settings and leave the other as it stands: auto, whether its releases apply themselves, or ring, which account is told; one left out or null stays. The rules of Settings hold: the vote or release's holder, and the vote alone to turn auto on, which takes a second vote as Settings says.", example = crate::examples::settings_edit)]
        SettingsEdit {
            link: LinkId,
            channel: String,
            auto: Option<bool>,
            ring: Option<Ring>,
        } = 25,
        #[tool_op(ends = later, description = "Follow channel (stable where the publisher names no other) of the network whose id is network, with no link to it needed yet: over an open link whose other end is known it does what Follow does, at once, and over the one the channel is followed over already where there are several; else release keeps the wish (Wanted lists it) and follows as crosspond says that such a link is known, with nobody asked again. Who opens the link is crosspond's to say (its Reach, for a network the founding offered). auto and ring as Follow takes them: auto on needs the validators' vote, and a second vote to let release's account update what runs (programs LetUpdate), which goes right after this one in the same request to the validators, link or no link. Said again it takes the newest ring and never turns auto off. Refused where nothing fills the subscriptions role and no link is known, since release would never hear of one. The vote or release's holder.", example = crate::examples::follow_network)]
        FollowNetwork {
            network: NetworkId,
            channel: String,
            auto: bool,
            ring: Option<AccountNumber>,
        } = 26,
        #[tool_op(ends = at_once, description = "Stop following channel of the network whose id is network, whichever link it is followed over, a closed one too (as Unfollow does for one link), or only wished for (Wanted): no more of it is taken, and release gives back the right to update what runs once no automatic channel is left. The vote or release's holder.", example = crate::examples::unfollow_network)]
        UnfollowNetwork { network: NetworkId, channel: String } = 27,
        #[tool_op(
            ends = at_once,
            description = "That the network over link heard, or can no longer hear, that what channel carried up to its release n goes together, word counting how often that was said of it: it is told next what else the channel carries by then. Only crosspond sends it, once the packet's ack lands or the packet can no longer be delivered.",
            example = crate::examples::bundle_taken
        )]
        BundleTaken {
            channel: String,
            link: LinkId,
            n: u64,
            word: u64,
            delivery: Delivery,
        } = 28,
    }
}

/// A channel this network is to follow once it is linked with the network that publishes it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Wanted {
    pub network: NetworkId,
    pub channel: String,
    pub auto: bool,
    pub ring: Option<AccountNumber>,
}

/// Whom a followed channel tells of what waits and what stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Ring {
    Nobody,
    Account(AccountNumber),
}

impl Origin {
    pub fn on(&self, channel: &str) -> Option<u64> {
        let Self::Released(issued) = self else {
            return None;
        };
        let on = issued.iter().find(|issued| issued.channel == channel);
        on.map(|issued| issued.n)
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
#[ask(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Published(PageResponse<Published>))]
    #[tool_query(description = "A page of channel's published releases, oldest first.", example = crate::examples::published)]
    Published { channel: String, page: PageRequest } = 0,
    #[ask(Reply::Release(Option<Published>))]
    #[tool_query(description = "Release n of channel as this network published it; null for none.", example = crate::examples::release)]
    Release { channel: String, n: u64 } = 1,
    #[ask(Reply::Subscribers(PageResponse<LinkId>))]
    #[tool_query(description = "A page of the links that follow channel here.", example = crate::examples::subscribers)]
    Subscribers { channel: String, page: PageRequest } = 2,
    #[ask(Reply::Follows(PageResponse<Follow>))]
    #[tool_query(description = "A page of the channels this network follows, each with its auto, ring account and state (LinkClosed once its link closed).", example = crate::examples::follows)]
    Follows { page: PageRequest } = 3,
    #[ask(Reply::Sources(PageResponse<Source>))]
    #[tool_query(description = "A page of where each program, view, core or web app takes its releases from.", example = crate::examples::sources)]
    Sources { page: PageRequest } = 4,
    #[ask(Reply::Arrival(Option<Arrival>))]
    #[tool_query(description = "Arrived release n: the release, its fetches and where it stands; null for none.", example = crate::examples::arrival)]
    Arrival { n: u64 } = 5,
    #[ask(Reply::Arrivals(PageResponse<Arrival>))]
    #[tool_query(description = "A page of the releases that arrived here, oldest first.", example = crate::examples::arrivals)]
    Arrivals { page: PageRequest } = 6,
    #[ask(Reply::Notes(Vec<Option<Note>>))]
    #[tool_query(description = "For each code asked, in order, the note of the release that carried it, published here or arrived and held; null for none.", example = crate::examples::notes)]
    Notes { codes: Vec<BlobId> } = 7,
    #[ask(Reply::Latest(PageResponse<Newest>))]
    #[tool_query(description = "A page of the newest arrival of each program, view, core or web app, by subject (program:<name>, view:<name>, core, web): where the update each one has stands, whether it waits for a go (GoLatest applies it) and whether asker gives that go (its ring account or an account release's holder lists).", example = crate::examples::latest)]
    Latest {
        page: PageRequest,
        asker: Option<AccountNumber>,
    } = 8,
    #[ask(Reply::Answers(PageResponse<Answered>))]
    #[tool_query(description = "A page of what each network following channel last answered to a release of each program, view, core or web app: the release, and what it made of it (Announced, AlreadyHave, NotSource, NotRunning) or why it was refused or never delivered.", example = crate::examples::answers)]
    Answers { channel: String, page: PageRequest } = 9,
    #[ask(Reply::Words(Option<Box<notifications_contract::Words>>))]
    #[tool_query(description = "For the notifications role alone, which hands it on to the one a notice concerns: the words of the notice change names, as this program reported it (an arrived release and where it stands, or how many of a followed channel's wait for a person); null where it words none.", example = crate::examples::words)]
    Words {
        change: Box<notifications_contract::Reported>,
    } = 10,
    #[ask(Reply::Followable(PageResponse<LinkId>))]
    #[tool_query(description = "A page of the links to networks known to take a follow: open, taking release's packets here, and heard to run release. Follow goes over any other open link too, and Follows says what that network answered. It does not say whether a network published anything.", example = crate::examples::followable)]
    Followable { page: PageRequest } = 11,
    #[ask(Reply::Origins(Vec<Option<Origin>>))]
    #[tool_query(description = "For each code asked, in order, what the network over link says of it: which release of each of its channels it is, that it never released it, or why it did not say. Null where release has no answer yet, or never asked. release asks about the code an arrival would replace, since a code that came with the founding or by hand carries no number, and an automatic channel replaces only what it knows to be older.", example = crate::examples::origins)]
    Origins { link: LinkId, codes: Vec<BlobId> } = 12,
    #[ask(Reply::Coming(PageResponse<Coming>))]
    #[tool_query(description = "A page of what each followed channel brings next: the arrivals still on the way, those that wait for the validators' vote, what its publisher said of them all (null while it may still send more), the arrivals the validators were last asked to vote for (what they were asked, and who has yet to answer, is the Asked query of the validators' program), and why they could not be asked.", example = crate::examples::coming)]
    Coming { page: PageRequest } = 13,
    #[ask(Reply::Checksums(Vec<Option<String>>))]
    #[tool_query(description = "For each code asked, in order, its checksum as the text to copy and hand on: the one this network issued as it published the code, else the one of the first release that brought it here; null where neither had one. Its first line is `checksum <sha256>`, the sha256 of the lines after it: a `file <id>` for each file of the release, `network <name>-<the first 8 digits of its id>` that issued it, a `validator <key>` for each validator that network had then, and the `source <address>` it was built from. Read it at the network that published the release: a file received any other way is that network's when Compare says its checksum is of it.", example = crate::examples::checksums)]
    Checksums { codes: Vec<BlobId> } = 14,
    #[ask(Reply::Compared(Compared))]
    #[tool_query(description = "Compares a file, by its code id, with a checksum as Checksums answered it, copied from the network that issued it: Same names the network, its validators and the source the file is from, OtherFile says the checksum is of other files, Changed that the text is not what was issued. It proves the file is the one the checksum names, not who wrote the checksum: take that from the network itself, never from whoever gave the file. A file's code id is the sha256 of `<kind> <length>`, a zero byte and its bytes, with kind program for a program or a view.", example = crate::examples::compare)]
    Compare { code: BlobId, checksum: String } = 15,
    #[ask(Reply::Wanted(PageResponse<Wanted>))]
    #[tool_query(description = "A page of the channels this network is to follow as soon as it is linked with their network (FollowNetwork), by network id. How that link stands is crosspond's Reaching to say; once it is known the channel is in Follows and no more here.", example = crate::examples::wanted)]
    Wanted { page: PageRequest } = 16,
}

/// How a file stands against a checksum copied from the network that issued it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Compared {
    /// The checksum is of this file.
    Same(Checksum),
    /// The checksum is of other files.
    OtherFile(Checksum),
    /// The checksum is not the one its own lines work out to: the text is not as it was issued.
    Changed { worked_out: [u8; 32] },
}

impl Compared {
    pub fn of(code: BlobId, text: &str) -> Result<Self, String> {
        let checksum = Checksum::read(text)?;
        let worked_out = checksum.worked_out();
        if worked_out != checksum.sum {
            return Ok(Self::Changed { worked_out });
        }
        Ok(match checksum.files.contains(&code) {
            true => Self::Same(checksum),
            false => Self::OtherFile(checksum),
        })
    }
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
    Answers(PageResponse<Answered>),
    Words(Option<Box<notifications_contract::Words>>),
    Followable(PageResponse<LinkId>),
    Origins(Vec<Option<Origin>>),
    Coming(PageResponse<Coming>),
    Checksums(Vec<Option<String>>),
    Compared(Compared),
    Wanted(PageResponse<Wanted>),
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
