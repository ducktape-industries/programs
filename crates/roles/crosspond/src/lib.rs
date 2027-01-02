//! What every program asks of whichever program fills the role `crosspond`: which networks are linked and
//! how each link stands, and the few ops others send of links. A packet to a linked network goes by the
//! trait `crosspond`, which the same program implements.
pub mod examples;

use ::program::{Feature, Interface};
use abi::carrier::crosspond::{Link, LinkId};
use abi::open::Open;
use abi::role::halo::Coordinators;
use abi::{AccountNumber, NetworkId, Refusal};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use crosspond_trait::Holder;

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Described,
    ::program::Act,
)]
#[act(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// One link closed for good.
    #[tool_op(ends = at_once, description = "End one link for good, both ways. What was still on its way ends as Closed, every program that waited is told, and the other network closes its end as it hears. Linking again later makes a new link with roles of its own, so say that it can't be undone before you ask for it. To stop only one thing, such as their mirrors, take that role from the link instead, as the guide of whoever keeps the links says. Whoever decides about links (Holder), or the validators' vote.", example = crate::examples::close)]
    Close { link: LinkId } = 2,
    /// The sender's own op on a program of a linked network.
    #[tool_op(ends = later, returns = u64, description = "Run an op on a program of a linked network, as yourself: there you act as the account that network keeps for you, allowed what any account there may do. port is the role the program fills there, never its name, and that network must have opened it to this link. op is that program's op, given as JSON like any other where a program fills the role here too, else as its bytes. To write to people there, use a room shared with that network instead. deadline, in unix ms, has it refused there if it arrives later; null for none. Any account of this network. Answers the packet's number at once, for Status, and ends with what came of it there: the program's answer or its refusal, unauthorized where the role is not open to this link, unsupported where no program fills it, or the link closing first. Refused here not_found for no such link, wrong_state for a closed one, not_yet until the other network has linked back, capacity for an op too large to carry.", example = crate::examples::send)]
    Send {
        to: LinkId,
        port: String,
        op: Vec<u8>,
        deadline: Option<u64>,
    } = 4,
    /// An account's card changed: the linked networks that know it get the new one.
    #[tool_op(ends = at_once, description = "Upkeep identity asks for as an account's name, picture or standing changes: linked networks that know it by an older card get the new one. Nobody has to send it; any account may, and a network that never met the account hears nothing.", example = crate::examples::bring_card)]
    BringCard {
        account: AccountNumber,
        after: Option<LinkId>,
    } = 60,
    /// Another try at a link this network decided on and has not open yet.
    #[tool_op(ends = at_once, returns = Tried, description = "Try once more to open a link this network decided on, once what stopped it (Unlinked says what) is gone. Any account: the vote for that link stands until it is open, so nobody has to sign again. Answers the link's number, or why this try opened none. Refused not_found where no link to that network is being opened.", example = crate::examples::seek)]
    Seek { network: NetworkId } = 67,
    /// Every link is closed and the door shut, as a network ends.
    #[tool_op(ends = at_once, description = "Close every link and take in no other network, for a network that is about to end, so that no other goes on waiting for it. It can't be undone. The first link closes with this op, the rest by themselves, one a block, and a link that is still being opened is given up. Leave a computer that runs crosspond up until Untold is empty: only then has every other network heard. With no link open it only stops others from coming in. Whoever decides about links (Holder), or the validators' vote.", example = crate::examples::close_all)]
    CloseAll = 68,
    /// Opens `role` to every network that reaches one of the roles `like`, now or by what is decided.
    #[tool_op(ends = at_once, description = "Let every network that uses one role here use another too: role is the one to open, and like names one or more roles whose networks get it. It is for an app that takes over from another under a role of its own, in the vote that brings it, so that linked networks reach the new one as they reached the old. Each network gets role as it has like: named for it where it was named for one of like, as a newcomer where it came in as one; newcomers are given role from then on where they are given one of like, and a network decided on for one of like before a link to it is open is decided on for role. It is worked out as the op lands, so a network linked while a vote runs is not left out. It shuts nothing. Whoever decides about links (Holder), or the validators' vote. Refused invalid_input for an empty like.", example = crate::examples::open_like)]
    OpenLike { role: String, like: Vec<String> } = 71,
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
    /// One link, closed ones too.
    #[ask(Reply::Link(Option<Link>))]
    #[tool_query(description = "How one link stands. peer is the other network's number for it, null until that side has linked back, before which nothing is sent. refused is why the last letters did not get through, or whose word this network's computers lack to carry them or the files it waits for, null once they do; a link just opened may name a reason until its next letter, so read it again before you call it broken. Beside them: closed, the other network's id, name and epoch length, the validators and epoch trusted, the height proven, and the numbers the next packet takes each way. null for a number no link has.", example = crate::examples::link)]
    Link { link: LinkId } = 0,
    /// What became of a packet sent from here.
    #[ask(Reply::Status(Option<Status>))]
    #[tool_query(description = "What became of a packet this network sent: Pending until the other network answers, Done with that answer, a refusal there among them, or Closed where the link closed first. null for none, and for one older than the last 64 its sender had ended on that link.", example = crate::examples::status)]
    Status { to: LinkId, seq: u64 } = 3,
    /// Who decides about this network's links.
    #[ask(Reply::Holder(Holder))]
    #[tool_query(description = "Who decides about this network's links: vote, the validators' alone, or the accounts that may without one.", example = crate::examples::holder)]
    Holder = 9,
    /// The links to one network.
    #[ask(Reply::Linked { links: Vec<LinkId>, next: Option<LinkId> })]
    #[tool_query(description = "The links, closed ones too, to the network with this id. A page: on from `after`, at most `limit` (64 if omitted or larger); next goes on.", example = crate::examples::to)]
    To {
        network: NetworkId,
        after: Option<LinkId>,
        limit: Option<u32>,
    } = 14,
    /// Where a linked network's computers meet.
    #[ask(Reply::Meeting(Option<Coordinators>))]
    #[tool_query(description = "Where a linked network's nodes meet, as it proved: its coordinators; null until it proved any.", example = crate::examples::meets)]
    Meets { link: LinkId } = 33,
    /// Every link, and what may come over it.
    #[ask(Reply::Links { links: Vec<Listed>, next: Option<LinkId> })]
    #[tool_query(description = "Every network linked with this one: the first read for any question about another network. Each link has its number, the other network's id and own name, closed, roles (what that network may do here) and refused (why its last letters did not get through, null once they do). Closed ones stay in the list. Link has one whole. A page: on from `after`, at most `limit` (64 if omitted or larger); next goes on.", example = crate::examples::links)]
    Links {
        after: Option<LinkId>,
        limit: Option<u32>,
    } = 41,
    /// The links closed here that the other network has not said it closed too, or never linked back to.
    /// Whoever asks goes on where a program has no such query.
    #[ask(Reply::Linked { links: Vec<LinkId>, next: Option<LinkId> })]
    #[tool_query(description = "The links closed here whose other network has not said yet that it closed too, or that it never linked back. While one is listed, a computer that runs crosspond has to stay up for that network to hear. One that is gone for good never answers: Link's refused says why it isn't reached, and the guide of whoever keeps the links how to stop telling it. A page: on from `after`, at most `limit` (64 if omitted or larger); next goes on.", example = crate::examples::untold)]
    Untold {
        after: Option<LinkId>,
        limit: Option<u32>,
    } = 44,
    /// A network offered to this one that no link is open to.
    #[ask(Reply::Unlinked(Option<Open<Unlinked>>))]
    #[tool_query(description = "A network this one's founding offered to link with, while no link to it is open: name, what the offer calls it, and why, what kept the newest try from opening a link (Seek tries again), null while one is under way and before the first. Null once a link to it is open (To) and for a network no offer names.", example = crate::examples::unlinked)]
    Unlinked { network: NetworkId } = 50,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Link(Option<Link>) = 0,
    Status(Option<Status>) = 3,
    Linked {
        links: Vec<LinkId>,
        next: Option<LinkId>,
    } = 8,
    Holder(Holder) = 9,
    Meeting(Option<Coordinators>) = 32,
    Links {
        links: Vec<Listed>,
        next: Option<LinkId>,
    } = 39,
    Unlinked(Option<Open<Unlinked>>) = 46,
}

/// What became of a packet.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Status {
    Pending = 0,
    Refused { reason: String } = 1,
    Done(Result<Vec<u8>, Refusal>) = 2,
    Closed = 3,
}

/// What a `Seek` came to: the link it opened, or why it opened none.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Tried {
    Linked(LinkId) = 0,
    Failed { why: String } = 1,
}

/// A link as a list of links names it: `roles` are those this network takes packets for over it,
/// whether a port names the link, it joined while the door named the role, or the role's program takes
/// it from every link.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Listed {
    pub link: LinkId,
    pub network: NetworkId,
    pub name: String,
    pub closed: bool,
    pub refused: Option<String>,
    pub roles: Vec<String>,
}

/// A network offered to this one that no link is open to.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Unlinked {
    /// What the offer calls it.
    pub name: String,
    /// Why the newest try opened no link, none while one is under way or before the first.
    pub why: Option<String>,
}

/// The crosspond role as its askers speak to it.
pub struct Contract;

impl Interface for Contract {
    const NAME: &'static str = env!("CARGO_PKG_NAME");
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(abi::role::CROSSPOND);
    const BY_ROLE: bool = true;
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
    const ROUTES: &'static [u8] = Query::ANSWERS.routes;
    const OPTIONAL: &'static [Feature] = &[
        Feature {
            name: "visiting",
            without: "nobody can open a linked network's rooms and pages from here",
            asked: &["op Send", "query Link", "query Status", "query To"],
        },
        Feature {
            name: "cards",
            without: "linked networks go on showing the name and the picture they saw first",
            asked: &["op BringCard"],
        },
        Feature {
            name: "offered",
            without: "no network is offered for linking here, so there is none to try again",
            asked: &["op Seek", "query Unlinked"],
        },
        Feature {
            name: "like",
            without: "a new app is opened to each linked network by itself",
            asked: &["op OpenLike"],
        },
        Feature {
            name: "meeting",
            without: "nobody can see where a linked network's computers meet",
            asked: &["query Meets"],
        },
        Feature {
            name: "ending",
            without: "each link is closed by itself, and not all at once",
            asked: &["op CloseAll"],
        },
        Feature {
            name: "untold",
            without: "nobody can see which linked networks haven't heard yet that their link closed",
            asked: &["query Untold"],
        },
    ];
}
