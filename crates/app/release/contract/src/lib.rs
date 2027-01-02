//! The `release` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
pub mod examples;
mod guards;

use std::collections::BTreeSet;

use ::program::preview::LinkAction;
pub use ::program::{AccountNumber, ProgramId};
pub use abi::{BlobId, NetworkId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use crosspond_trait::{Carried, Delivery, LinkId, Request};
pub use guards::counts;
pub use release_protocol::{Checksum, Code, Issued, Params, Platform, Released, What};
pub use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "ducktape-industries/release";

pub const CODES_AT_ONCE: usize = crosspond_trait::MAX_PAGE as usize;

pub const ROLE: &str = <release_protocol::Op as protocol::Protocol>::ROLE;
pub const STABLE: &str = "stable";

pub const OBJECT: &str = "arrival";
pub const UPDATES: &str = "updates";

/// The first segment of the link to the switch for another network's updates, before the path of
/// crosspond-contract's `Offered`.
pub const FROM: &str = "from";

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
/// said that they go together: the validators are then asked for one vote for all of it, and for one apart
/// for what may be older than what runs. says is the publisher's newest such word, null while it may send
/// more.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Coming {
    pub link: LinkId,
    pub channel: String,
    /// The arrivals still being fetched or judged.
    pub on_the_way: BTreeSet<u64>,
    /// The arrivals that wait for the vote, and those held back from it as Review for a person to choose.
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
    pub request: Option<Request>,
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
    /// Its bytes are held and its account reviews it first, as why says: it reads the live code's old bytes otherwise, may be older, was undone here, takes on a role people trust, a program it calls runs another interface here or none, or it needs newer rules than this network runs; over is the code it was held against, the one that runs where its Set would land, which a go sets it over where release may Set it, and the vote elsewhere. A core is held so only where it may be older than one that runs: no go and no vote puts it in, over is the commit of a core that runs, or the release's own first file where what runs names none, and nobody is told.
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
        "Carries finished apps between networks: brings the new versions another network publishes, so that they go in by themselves or in one vote, and shares yours with the networks that follow this one. Reach for it when somebody wants updates, is asked to approve each one and could have them go in by themselves, wants that off again, asks why one has not come, or wants to give others an app they made. It brings new versions of what already runs here, and adds an app only where a new version leaves to it what the version before did itself; any other is added on the Software page (updates). It carries code, not its source. Following takes the validators' vote and a link to the other network, which crosspond opens. Read follows for whom this network follows, coming for what is on its way and latest for where each update stands. Its guide has ## Turning updates on, ## When an update has not come and ## Share an app with other networks."
    )]
    #[borsh(use_discriminant = true)]
    #[repr(u8)]
    pub enum Op {
        #[tool_op(ends = at_once, description = "Share code that this network holds with every network that follows channel. stable is the channel the others are meant to follow, and one that nobody follows reaches nobody (subscribers). A network that crosspond keeps out of app updates here is told once it may use them again. what is the app and its code: program or view, under the name it has here, with params kept where the new code runs on any a network that follows may have, as when it reads none, whatever you set for your own, and changed where each has to set others first: nobody is asked for such a release, so note says what to set; core, a node's and a halo's binary for each platform; or web, a blob of the kind web. note says what a person can do now that they could not before: it is all the others read of it. source is the duck:// address of the commit it was built from, and a core has to name it, since others tell by it whether they run that core already. Sent by whoever holds the app's name, for core and web whoever holds release's, or by the validators' vote. Refused for code that is not held here, for code the channel's newest release carries already with other words, and for a short while after release itself was updated. The same sent twice is published once. Returns its number in the channel. Send bundle after the last of what goes together: until then followers that vote on updates ask nobody.", returns = u64, example = crate::examples::publish)]
        Publish {
            channel: String,
            what: What,
            note: String,
            source: Option<String>,
            tag: Option<String>,
        } = 0,
        #[tool_op(ends = later, description = "Follow channel (stable unless the publisher names another) of the network over link, one that is linked already; follow_network takes that network's id, linked or not. auto true: what fits goes in by itself, what waits here already and what comes, which takes the validators' vote and then a second one, let_update of programs, and this guide's ## Turning updates on asks for both at once. auto false: what comes is fetched, and the validators are asked once for all of it, and once more for what may be older than what runs. ring is the account told of what waits for a person and of what went wrong, null for nobody. Sent by release's holder or the vote, with auto true by the vote alone. Said again of a channel followed already it takes the new ring and never turns auto off. Refused, naming the op that opens it, while this network has the role crosspond/release shut to that link, since nothing published there would come in. It ends as the other network answers, and follows then says following, or refused with why, as by a network that runs no release.", example = crate::examples::follow)]
        Follow {
            link: LinkId,
            channel: String,
            auto: bool,
            ring: Option<AccountNumber>,
        } = 1,
        #[tool_op(ends = at_once, description = "Take nothing more from channel over link. Each app that came from it takes its next version from whichever followed channel sends one first. A channel that is not followed is left as it is, and one over a closed link ends too. Sent by release's holder or the vote.", example = crate::examples::unfollow)]
        Unfollow { link: LinkId, channel: String } = 2,
        #[tool_op(ends = at_once, description = "Set both auto and ring of a followed channel at once, as follow has them; settings_edit changes one and leaves the other. Turning auto on puts in what waits for the vote too, where it fits. As the last automatic channel is turned off, release gives back its right to change what runs. Sent by release's holder or the vote, and by the vote alone to turn auto on.", example = crate::examples::settings)]
        Settings {
            link: LinkId,
            channel: String,
            auto: bool,
            ring: Option<AccountNumber>,
        } = 3,
        #[tool_op(ends = at_once, description = "Take one app's versions from channel over link from now on, where several followed channels carry it: subject is program:<name>, view:<name>, core or web. What another channel sends of it is passed over, and the chosen one is asked for its newest again. Sent by release's holder or the vote.", example = crate::examples::source)]
        Source {
            subject: String,
            link: LinkId,
            channel: String,
        } = 4,
        #[tool_op(ends = later, description = "Say yes to one arrived release that waits for a person: arrival is its number, as latest answers it. One in review goes in as it is, so read why it was held first; a core in review doesn't go in at all, since it may be older than the one that runs, and Software offers the newest one the network's own node knows of. One whose fetch failed or was withdrawn is fetched again, and one that programs refused, or that did not land, is tried again. Where release may not put it in by itself (its channel is not automatic, or it is a core or a web app) the validators' vote does, and this is refused with whom to ask. Refused too for one that needs newer rules, which goes in once those begin. One told to go already, or landed, is done. Sent by the account the channel rings, or by release's holder or the vote. It ends once the release landed, or did not, with why; arrival says how it stands.", example = crate::examples::go)]
        Go { arrival: u64 } = 5,
        #[tool_op(ends = at_once, description = "Stop fetching one arrived release; go fetches it again. Sent by the account its channel rings, or by release's holder or the vote.", example = crate::examples::withdraw)]
        Withdraw { arrival: u64 } = 6,
        #[tool_op(ends = at_once, description = "Tells the next followers of channel what they were not told yet. release books it itself after each publish and nobody has to send it; any account may.", example = crate::examples::send)]
        Send { channel: String, n: u64 } = 7,
        #[tool_op(ends = at_once, description = "Tells the network over link the next page of what channel carries. release books it itself as the page before is answered and nobody has to send it; any account may.", example = crate::examples::catch_up)]
        CatchUp { channel: String, link: LinkId } = 8,
        #[tool_op(ends = at_once, description = "Only crosspond sends it: whether the network over link agreed to be followed.", example = crate::examples::answered)]
        Answered {
            link: LinkId,
            channel: String,
            delivery: Delivery,
        } = 9,
        #[tool_op(ends = at_once, description = "Only crosspond sends it: how fetching one file of an arrived release ended.", example = crate::examples::carried)]
        Carried { arrival: u64, carried: Carried } = 10,
        #[tool_op(ends = later, description = "Say go to every newest release that waits for one and is yours to say it to, one page of apps after after. It passes over what is held for review, which each take a go of their own, what is being fetched, and what is another account's to answer. Any account may send it. Returns the app to go on after, null once all are done, and ends as the releases it moved do; latest says how each stands.", returns = Option<String>, example = crate::examples::go_latest)]
        GoLatest { after: Option<String> } = 11,
        #[deprecated(
            note = "release hears from programs and valset itself as an arrival's code is scheduled, lands or ends, so nothing needs to ask it to look"
        )]
        #[tool_op(
            ends = at_once,
            description = "Reads anew where one arrived release stands. release hears all of that by itself, so nobody has to send it. Any account may."
        )]
        Settle { arrival: u64 } = 12,
        #[tool_op(ends = at_once, description = "Only crosspond sends it: what the network over link made of release n of channel, kept for answers.", example = crate::examples::taken)]
        Taken {
            channel: String,
            link: LinkId,
            n: u64,
            delivery: Delivery,
        } = 13,
        #[deprecated(
            note = "release schedules with programs' Schedule and hears at the subscriptions role how each Set ends"
        )]
        #[tool_op(
            ends = at_once,
            description = "Only programs sends it: how the change that brought an arrived release ended."
        )]
        SetEnded {
            arrival: u64,
            ended: programs_role::ChangeEnded,
        } = 14,
        #[tool_op(
            ends = at_once,
            description = "Only the subscriptions role sends it: a change to a name, to the core or to the web app, which moves the arrivals that carry that code or were held because of it."
        )]
        Announced(subscriber_trait::Announcement) = 15,
        #[tool_op(
            ends = at_once,
            description = "Only release sends it, to itself: judges one arrived release against what runs, and puts it in or leaves it for a person.",
            example = crate::examples::judge
        )]
        Judge { arrival: u64 } = 16,
        #[tool_op(
            ends = at_once,
            description = "Only the scheduler sends it: a judging was refused, and that arrival ends set_refused with why.",
            example = crate::examples::judge_refused
        )]
        JudgeRefused {
            arrival: u64,
            refused: scheduler_role::RunRefused,
        } = 17,
        #[tool_op(
            ends = at_once,
            description = "Only release sends it, to itself: begins to hear what programs and the validators change.",
            example = crate::examples::hear
        )]
        Hear { after: Option<String> } = 18,
        #[tool_op(
            ends = at_once,
            description = "Only crosspond sends it: which release of its channels a code that runs here is, as its publisher says.",
            example = crate::examples::origin_told
        )]
        OriginTold {
            arrival: u64,
            code: BlobId,
            delivery: Delivery,
        } = 19,
        #[tool_op(
            ends = at_once,
            description = "The next page of what an upgrade of release began. release books it itself and nobody has to send it; any account may."
        )]
        CarryOn = 20,
        #[tool_op(
            ends = at_once,
            description = "Say that what channel carries now goes together and that no more of it is on its way. Send it after your last publish, after a single one too. Until then a follower that votes on updates fetches what came and asks nobody; with it its validators are asked once, for all of it. note says in plain words what the releases since the last such word bring, and stands in that request. Sent by whoever published the channel's newest release, by release's holder or by the vote. Refused where the channel carries nothing, and for a short while after release itself was updated.",
            example = crate::examples::bundle
        )]
        Bundle { channel: String, note: String } = 21,
        #[tool_op(
            ends = at_once,
            description = "Tells the next followers of channel that what it carries goes together. release books it itself after bundle and nobody has to send it; any account may.",
            example = crate::examples::send_bundle
        )]
        SendBundle { channel: String } = 22,
        #[tool_op(
            ends = at_once,
            description = "Only release sends it, to itself: asks the validators for one vote for all that a channel brought and fits.",
            example = crate::examples::ask_for_votes
        )]
        AskForVotes { link: LinkId, channel: String } = 23,
        #[tool_op(
            ends = at_once,
            description = "Only the scheduler sends it: the validators could not be asked, and coming keeps why.",
            example = crate::examples::not_asked
        )]
        NotAsked {
            link: LinkId,
            channel: String,
            refused: scheduler_role::RunRefused,
        } = 24,
        #[tool_op(ends = at_once, description = "Change auto or ring of a followed channel and leave the other: one left out or null stays as it is, and who may is as in settings. auto false over the link follows answers turns automatic updates off.", example = crate::examples::settings_edit)]
        SettingsEdit {
            link: LinkId,
            channel: String,
            auto: Option<bool>,
            ring: Option<Ring>,
        } = 25,
        #[tool_op(ends = later, description = "Take the new versions of apps that the network with this id publishes in channel (stable unless it names another). Where a link to it is up it is followed at once; otherwise the wish is kept (wanted) and followed as soon as crosspond has the link, with nobody asked again; follows then says how it stands. auto and ring are as in follow, so auto true puts in what waits here already too. Said again it takes the newest ring and never turns auto off. Sent by release's holder or the vote, with auto true by the vote alone. Refused where a link is up that the role crosspond/release is shut to here, as follow is, and where none is up and nothing here fills the subscriptions role, which is how release hears of one. This guide's ## Turning updates on has the one request for the link, this and the right to install.", example = crate::examples::follow_network)]
        FollowNetwork {
            network: NetworkId,
            channel: String,
            auto: bool,
            ring: Option<AccountNumber>,
        } = 26,
        #[tool_op(ends = at_once, description = "Take nothing more from channel of the network with this id, over whichever link it is followed, or drop the wish to follow it (wanted). Once no automatic channel is left release gives back its right to change what runs. Sent by release's holder or the vote.", example = crate::examples::unfollow_network)]
        UnfollowNetwork { network: NetworkId, channel: String } = 27,
        #[tool_op(
            ends = at_once,
            description = "Only crosspond sends it: whether the network over link heard that what channel carries goes together.",
            example = crate::examples::bundle_taken
        )]
        BundleTaken {
            channel: String,
            link: LinkId,
            n: u64,
            word: u64,
            delivery: Delivery,
        } = 28,
        #[tool_op(
            ends = at_once,
            description = "Only release sends it, to itself, the block after a channel was turned automatic: asks the validators to let it install what comes, unless they have by then."
        )]
        AskToBeLet = 29,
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

/// How following a channel of one network stands, whichever link it goes over.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Followed {
    pub auto: bool,
    pub ring: Option<AccountNumber>,
    /// Null while this network waits for a link to that one.
    pub state: Option<Following>,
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
    #[tool_query(description = "What this network published in channel, oldest first, a page at a time.", example = crate::examples::published)]
    Published { channel: String, page: PageRequest } = 0,
    #[ask(Reply::Release(Option<Published>))]
    #[tool_query(description = "Release n of channel as this network published it, or null.", example = crate::examples::release)]
    Release { channel: String, n: u64 } = 1,
    #[ask(Reply::Subscribers(PageResponse<LinkId>))]
    #[tool_query(description = "The links of the networks that follow channel here, a page at a time. Ask it before you publish: a channel nobody follows reaches nobody. A network that crosspond keeps out of app updates stays in this list and is told nothing until it may use them again (crosspond's connections says which may).", example = crate::examples::subscribers)]
    Subscribers { channel: String, page: PageRequest } = 2,
    #[ask(Reply::Follows(PageResponse<Follow>))]
    #[tool_query(description = "The channels this network follows, a page at a time, each with whether updates go in by themselves (auto), who is told (ring), and how it stands: asking, following, refused with why, or link_closed, after which it is followed anew over the link that took the closed one's place. One not linked yet is in wanted.", example = crate::examples::follows)]
    Follows { page: PageRequest } = 3,
    #[ask(Reply::Sources(PageResponse<Source>))]
    #[tool_query(description = "Which followed channel each app takes its versions from, a page at a time; source changes it.", example = crate::examples::sources)]
    Sources { page: PageRequest } = 4,
    #[ask(Reply::Arrival(Option<Arrival>))]
    #[tool_query(description = "One arrived release by its number: what it is, how fetching it stands and where it got to; null for none.", example = crate::examples::arrival)]
    Arrival { n: u64 } = 5,
    #[ask(Reply::Arrivals(PageResponse<Arrival>))]
    #[tool_query(description = "Every release that arrived here, oldest first, a page at a time. latest answers only the newest of each app.", example = crate::examples::arrivals)]
    Arrivals { page: PageRequest } = 6,
    #[ask(Reply::Notes(Vec<Option<Note>>))]
    #[tool_query(description = "For each code asked, in order, what the release that carried it said it changes, whether it was published here or came from another network; null for none. The code an app runs is in programs' program.", example = crate::examples::notes)]
    Notes { codes: Vec<BlobId> } = 7,
    #[ask(Reply::Latest(PageResponse<Newest>))]
    #[tool_query(description = "Where each app's update stands: the newest release that arrived for it, by subject (program:<name>, view:<name>, core, web), a page at a time, with its note, its state, whether it waits for a go and whether asker is one who may give it. Ask it when somebody wants to know what is new or why an update has not come; the guide's ## When an update has not come says what each state means.", example = crate::examples::latest)]
    Latest {
        page: PageRequest,
        asker: Option<AccountNumber>,
    } = 8,
    #[ask(Reply::Answers(PageResponse<Answered>))]
    #[tool_query(description = "What each network that follows channel made of the last release of each app, a page at a time: announced, it acts on it; already_have; not_source, it takes that app from another channel; not_running, it does not run that app, which goes in there only with a new version of the one it was split off from; or why it refused or was never reached.", example = crate::examples::answers)]
    Answers { channel: String, page: PageRequest } = 9,
    #[ask(Reply::Words(Option<Box<notifier_trait::Words>>))]
    #[tool_query(description = "Only for the notifications role, which hands it on: the words of one notice about an arrived release, or null.", example = crate::examples::words)]
    Words {
        change: Box<notifier_trait::Reported>,
    } = 10,
    #[ask(Reply::Followable(PageResponse<LinkId>))]
    #[tool_query(description = "The links to networks that release can follow over right now, a page at a time. It does not say whether one of them published anything.", example = crate::examples::followable)]
    Followable { page: PageRequest } = 11,
    #[ask(Reply::Origins(Vec<Option<Origin>>))]
    #[tool_query(description = "For each code asked, in order, which release of its channels the network over link says that code is, that it never released it, or why it did not say; null where it was not asked yet. It is how an update is known to be newer than what runs.", example = crate::examples::origins)]
    Origins { link: LinkId, codes: Vec<BlobId> } = 12,
    #[ask(Reply::Coming(PageResponse<Coming>))]
    #[tool_query(description = "What each followed channel brings next, a page at a time: the releases still on their way, those that wait for the vote or, where latest says review, for a person to choose them, what the publisher said of them all (null while more may come), those the validators were last asked for, and why they could not be asked. Who has yet to answer is in valset's asked.", example = crate::examples::coming)]
    Coming { page: PageRequest } = 13,
    #[ask(Reply::Checksums(Vec<Option<String>>))]
    #[tool_query(description = "For each code asked, in order, its checksum as text to hand on, or null: the one issued here as it was published, else the one it first came here with. Its first line is the sha256 of the lines under it, which name its files, the network and validators that issued it and its source. compare holds a file against such a text.", example = crate::examples::checksums)]
    Checksums { codes: Vec<BlobId> } = 14,
    #[ask(Reply::Compared(Compared))]
    #[tool_query(description = "Whether a file is the one a checksum names: code is the file's code id, and checksum the text as checksums answered it at the network that published it. same names that network, its validators and the source; other_file, the text is of other files; changed, the text is not as it was issued. It does not prove who wrote the text, so copy it from the publisher itself and never from whoever gave you the file.", example = crate::examples::compare)]
    Compare { code: BlobId, checksum: String } = 15,
    #[ask(Reply::Wanted(PageResponse<Wanted>))]
    #[tool_query(description = "The channels this network follows as soon as it is linked with their network, a page at a time, by network id. Why there is no link yet is crosspond's reaching.", example = crate::examples::wanted)]
    Wanted { page: PageRequest } = 16,
    #[ask(Reply::Followed(Option<Followed>))]
    #[tool_query(description = "How this network follows channel of one network, named by its id: whether updates go in by themselves (auto), who is told (ring), and how it stands (state) as in follows, null while it waits for a link. Null where it does not follow that channel, or follows it while that network may send no releases here (crosspond's role_from), so nothing comes, or followed it over a link that closed and has a new one since, over which nobody asked for it again. Ask it after follow_network or unfollow_network, which name a network the same way.", example = crate::examples::followed)]
    Followed { network: NetworkId, channel: String } = 17,
    #[ask(Reply::LinkPreviews(store::labels::Labels))]
    #[tool_query(description = "What a link into release is called. It has one kind: [from, <id>, https, <its public node>], with that network's id in 64 hex digits, is the switch for its updates, for a network this one was offered as it was founded or a link is open to. Null for every other path.", example = crate::examples::link_previews)]
    LinkPreviews(store::labels::LinkPreviews) = 18,
    #[ask(Reply::LinkActions(Vec<LinkAction>))]
    #[tool_query(description = "What reader may send from the switch for another network's updates, by its link as in link_previews: Turn on, which links the two networks where no link is open, follows that network's stable channel and lets its new versions install by themselves; Turn off, which takes nothing more from it and leaves the link; and Try again where the last try opened no link, which any account may. The first two are the reader's own vote where theirs is all it takes, else a request to everybody who votes. Empty for every path that link_previews calls nothing.", example = crate::examples::link_actions)]
    LinkActions {
        path: Vec<String>,
        reader: AccountNumber,
    } = 19,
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
    Words(Option<Box<notifier_trait::Words>>),
    Followable(PageResponse<LinkId>),
    Origins(Vec<Option<Origin>>),
    Coming(PageResponse<Coming>),
    Checksums(Vec<Option<String>>),
    Compared(Compared),
    Wanted(PageResponse<Wanted>),
    Followed(Option<Followed>),
    LinkPreviews(store::labels::Labels),
    LinkActions(Vec<LinkAction>),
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
