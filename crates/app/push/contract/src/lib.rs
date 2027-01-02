//! The push program's interface, and the wire between a network's sender and the app publisher's relay
//! (pushd): the batch the sender signs and the receipt the relay answers. What a device asks, and what
//! it and the sender seal to each other, is the role's (`push-role`), whichever program fills it.
pub mod cards;
pub mod devices;
mod interface;
mod limit;
mod seen;
#[cfg(test)]
mod tests;

pub use abi::NetworkId;
pub use abi::carrier::crosspond::LinkId;
use abi::open::Open;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as URL;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use cards::{Card, Shown};
use crosspond_trait::Delivery;
use devices::{Device, Retired};
pub use interface::*;
pub use limit::*;
use notifications_trait::ToCarry;
pub use push_role::{
    Address, Authority, CARRIED, End, Enrolled, EnrolledCard, Enrollment, Holder, Key, LEAST,
    Letter, Opened, Path, ROLE, Reads, Registration, RelayAt, Routed, SaidBy, Saw, Says, Sealed,
    Token, Told, What, carried, uncarried, words,
};
pub use seen::*;
use store::progress::ProgressAsk;
use store::{PageRequest, PageResponse};
use subscriber_trait::Announcement;

pub const PROGRAM: &str = "ducktape-industries/push";
pub const PURPOSE: &str = "push-batch/v1";
pub const BATCH_TARGET: &str = "/v1/batch";
pub const BATCH_HEADER: &str = "push-batch";

const MALFORMED: u16 = 400;
const FOR_ANOTHER_RELAY_OR_FROM_NOBODY_NAMED: u16 = 421;

const ADDRESS: &str = "@ducktape-industries/task/12";

/// What the relay asks a provider to wake a device for, since it cannot open the letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Class {
    Alert,
    Ring,
    /// A notice is over: it may arrive whenever the device is next awake.
    Withdraw,
    /// A ring is over: a device ringing now has to hear it now.
    RingOver,
    /// A card the device shows moves on; its letter is a `Progress`, sealed to the card.
    Card(Shown),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Wake {
    pub token: Vec<u8>,
    pub class: Class,
    /// A `Letter`, sealed to the device.
    pub letter: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Header {
    pub path: Path,
    pub destination: Key,
    pub sequence: u64,
    pub bytes: u64,
    pub digest: [u8; 32],
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Signed {
    pub header: Header,
    pub signature: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Receipt {
    pub gone: Vec<u32>,
}

pub fn never_taken(status: u16) -> bool {
    matches!(status, MALFORMED | FOR_ANOTHER_RELAY_OR_FROM_NOBODY_NAMED)
}

pub fn statement(program: &str, header: &Header) -> Vec<u8> {
    abi::view_sign::statement(program, PURPOSE, &abi::encode(header))
}

pub fn header_value(signed: &Signed) -> String {
    URL.encode(abi::encode(signed))
}

pub fn read_header(value: &str) -> Option<Signed> {
    let bytes = URL.decode(value).ok()?;
    abi::decode(&bytes).ok()
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Described,
)]
#[tool_about(
    "Gets this network's notices and calls to phones and browsers whose app is closed, and moves the cards people keep on their lock screen. Use it when someone asks why their phone stays quiet (## When a phone stays quiet) and to turn phone notices on: Routed answers null while this network wakes no phone, and SetRoute changes that (## Turn phone notices on). On the network whose relay others send through, sent says how many phone notifications each of them sent a day and SetLimit limits them (## Limit what linked networks send). Nothing is sent to a person from here: which acts ring, and how to reach someone who is away, is attribution's. Neither the chain nor the relay that wakes the phone can read what a notice says."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "From a linked network's push program alone, over crosspond: the key that sends for that network, null to take it back. It answers the relay this network's own sender uses, by the URL another network reaches it at, or why it has none to say.", returns = RelaySaid, example = delegated_example)]
    Delegated { key: Option<Key> } = 1,
    #[tool_op(ends = at_once, description = "From a device, for itself: wake it no more, and take down every card it raised.", example = unregister_example)]
    Unregister = 3,
    #[tool_op(ends = at_once, description = "Turn phone notices on for this network, or off with null: whose computer sends, and through which relay. key is the node key of the computer this program is placed on; it reads what each notice says to seal it for the phone, so name one that may read here. relay is copied from the Routed of a network that already sends through it, but for at: that is the relay's https address, or the name of an egress service of this network with that base, and a name another network gives there is its own, whose address is the base its egress answers in Endpoint. link is this network's link to the one that keeps the relay's sending keys, null on that one itself. By the validators' vote or the holder of this program's name, so ask them through approvals. Refused over a link that is closed. Answers the numbers of the packets sent over the link, not that they arrived; the guide's ## Turn phone notices on has the steps and how to see it works.", returns = Update, example = set_route_example)]
    SetRoute { route: Option<Routed> } = 5,
    #[tool_op(ends = at_once, description = "From a phone or a browser, for itself, as the app opens there: how to wake it, sealed to the sending computer. Again replaces it. Nobody sends it for a person: they open the app on that device and allow notifications.", example = enroll_example)]
    Enroll {
        sender: Key,
        sealed: Sealed<Open<Enrollment>>,
    },
    #[tool_op(ends = at_once, description = "From a phone, for itself: put a card of the thing at address (a duck:// path without the network, such as @ducktape-industries/task/12) on its lock screen, which its person does in the app. asks is how that thing's program is asked how far along it is, the first bytes of its link_progress query and of the reply; sealed is where the card is sent, sealed to the sending computer. The card moves by itself each time the program announces at address, and goes when the thing is over. Again replaces it. Refused where that program answers no progress anyone may read there, or that it is over.", example = raise_example)]
    RaiseCard {
        address: String,
        asks: ProgressAsk,
        sender: Key,
        sealed: Sealed<Open<Enrollment>>,
    },
    #[tool_op(ends = at_once, description = "From a phone, for itself: the card of address was taken down, so send it nothing more.", example = lower_example)]
    LowerCard { address: String },
    #[tool_op(ends = at_once, description = "From the program at the subscriptions role alone: something happened at an address a card shows.", example = announced_example)]
    Announced(Announcement),
    #[tool_op(ends = at_once, description = "From the sending computer alone: these cards can be sent nothing, so drop each that was not raised again since.", example = drop_example)]
    DropCards { cards: Vec<Retired> },
    #[tool_op(ends = at_once, description = "From the sending computer alone: the enrollments of these devices can't be read, so drop each that did not enroll again since.", example = drop_devices_example)]
    DropDevices { devices: Vec<Retired> },
    #[tool_op(ends = at_once, description = "From a device, for itself: its person saw these notices there, sealed to the sending computer. One that still waited goes to no phone, and one that went is taken down there. Up to 100 are read from one op. Ask SeenTo first: null means that nobody needs telling.", example = seen_example)]
    Seen {
        sender: Key,
        sealed: Sealed<Open<Saw>>,
    },
    #[tool_op(ends = at_once, description = "From the sending computer alone: what these devices said was seen is taken in.", example = drop_seen_example)]
    DropSeen { seen: Vec<SeenAt> },
    #[tool_op(ends = at_once, description = "From the sending computer alone: keep these alerts back a minute, since another device of the account is up and its person may see them there.", example = wait_example)]
    Wait { waits: Vec<Waiting> },
    #[tool_op(ends = at_once, description = "From this program's own booked run alone: the minute Wait asked for is over.", example = waited_example)]
    Waited { waits: Vec<Waiting> },
    #[tool_op(ends = at_once, description = "From the sending computer alone: a signed batch of wakes, which is posted to the relay through egress. That the op applied says only that the batch is on its way: Handed answers what came of it. One that failed is sent again as it is, before any later one, and the relay sends nothing twice under one number. An enrollment or a card the relay calls gone is dropped, unless it was replaced since.", example = send_batch_example)]
    SendBatch {
        signed: Signed,
        body: Vec<u8>,
        wakes: Vec<Retired>,
    },
    #[tool_op(ends = at_once, description = "Give this network push through the relay of another it is linked with, or is to be linked with, by the validators' vote or the holder of this program's name. network is that network's genesis id, as crosspond's Link answers it, and key the node key of the node here this program is placed on, as in SetRoute. Its push is told the key over the link and answers with its relay, which is the route from then on: Routed answers it. Until then RouteAsked says what it waits for, and why where nothing came of it. With no link to that network open yet it waits for one. The people here then trust that network with where their wake-ups go, and neither it nor the relay reads what a notice says.", example = route_through_example)]
    RouteThrough { network: NetworkId, key: Key },
    #[tool_op(ends = at_once, description = "What the network RouteThrough named answered, as crosspond hands it over. Not for people or agents.", example = relay_said_example)]
    RelaySaid { delivery: Delivery },
    #[tool_op(ends = at_once, description = "From this program itself alone, once it heard that link is open: ask the network RouteThrough named for its relay over it. Where no route waits for a link any more it asks nothing.", example = ask_over_example)]
    AskOver { link: LinkId },
    #[tool_op(ends = at_once, description = "How many phone notifications a linked network may send a day through the relay this network runs: each of them with network null, or one that gets a number of its own, by its genesis id. a_day null takes the number away, so that one goes by what holds for all again. This network's own are not counted. Past it a network's notices and calls wake no phone until the next day begins in UTC, and are not sent later: its people still find them in the app. Silent ones count too, such as one that takes a notice down. By whom crosspond's Holder names, or the validators' vote. Read sent before you set it, and take a number far above what each sends on its busiest day: a limit is there to stop a flood, and no ordinary day should reach it. 0 is refused, since crosspond's Decide turns off a network's, and so is a network this one was never linked with.", example = set_limit_example)]
    SetLimit {
        a_day: Option<u64>,
        network: Option<NetworkId>,
    },
    #[tool_op(ends = at_once, description = "From the relay this network runs alone, signed with its key: what it counted of each linked network's notices since the start of a day. The same told again adds nothing. Not for people or agents.", example = tally_example)]
    Tally { of: Vec<Tallied> },
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    program::Ask,
    program::Described,
)]
#[ask(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Authority(Option<Authority>))]
    #[tool_query(description = "Which key sends for a linked network, or for this one where link is null, as a relay asks it; null for none.", example = sender_example)]
    Sender { link: Option<LinkId> } = 1,
    #[ask(Reply::Authority(Option<Authority>))]
    #[tool_query(description = "The key this network sends with and the way to its relay. Null while phone notices are off, and also while the link they go over is closed: Routed tells the two apart.", example = outbound_example)]
    Outbound,
    #[ask(Reply::Devices(PageResponse<Device>))]
    #[tool_query(description = "An account's phones and browsers that can be woken now, by key, a page at a time; what each sealed stays sealed. Empty for somebody who never opened the app on a phone here, nor allowed notifications in a browser: they see their notices when they next open it. A page may be empty and still have next.", example = devices_example)]
    Devices { account: u64, page: PageRequest },
    #[ask(Reply::Registration(Option<Registration>))]
    #[tool_query(description = "Kept for apps from before Registered, which answers the same and is the one to read.", example = registration_example)]
    Registration { account: u64, key: Vec<u8> },
    #[ask(Reply::Routed(Option<Open<Routed>>))]
    #[tool_query(description = "Whether phone notices are on, and how: the sending computer's key, the relay, the link to its network. Null means that no phone here is woken until SetRoute.", example = routed_example)]
    Routed,
    #[ask(Reply::Registered(Option<Open<Registration>>))]
    #[tool_query(description = "One device's own enrollment, or null. An app reads it to see whether to enroll again: null, or another sender or generation than now, says yes.", example = registered_example)]
    Registered { account: u64, key: Vec<u8> },
    #[ask(Reply::Cards(PageResponse<Open<Card>>))]
    #[tool_query(description = "The cards one device has on its lock screen, by address. stands false says that nothing moves one any more, and its device raises it again.", example = cards_example)]
    Cards {
        account: u64,
        key: Vec<u8>,
        page: PageRequest,
    },
    #[ask(Reply::Cards(PageResponse<Open<Card>>))]
    #[tool_query(description = "Every device's card of the thing at address, a duck:// path without the network.", example = cards_at_example)]
    CardsAt { address: String, page: PageRequest },
    #[ask(Reply::SeenTo(Option<Key>))]
    #[tool_query(description = "The key a device seals a Seen to, or null where no other device of the account would be told.", example = seen_to_example)]
    SeenTo { account: u64, key: Vec<u8> },
    #[ask(Reply::Says(Option<Open<Says>>))]
    #[tool_query(description = "To the sending computer alone: what one notice says, for the letter to the phone; null where it stands no more or nothing is left to say of it, and then no phone is woken for it. Anyone else reads their own with the notifications program's Told.", example = says_example)]
    Says { change: u64 },
    #[ask(Reply::RouteAsked(Option<Open<RouteAsked>>))]
    #[tool_query(description = "The route asked for with RouteThrough that is not set yet: through which network, with which key, and whether it waits for a link to that network, for its answer, or came to nothing and why. Null once it is set, which Routed then answers, and where none was asked for.", example = route_asked_example)]
    RouteAsked,
    #[ask(Reply::Waking(Option<Open<Waking>>))]
    #[tool_query(description = "Whether a notice reaches a phone here whose app is closed, and how: the sending key and, in through, the network whose relay it goes through, null for a relay of this network's own. Null while none does: no route is set (Routed), the link it goes over is closed, or this program no longer runs on the computer that holds the key, as when somebody stopped it there. limit_reached is null unless the network whose relay it is lets a_day of this network's notices go a day and as many went: then phones here stay quiet, for calls too, until day, in UTC from 1970, is over, and what came meanwhile stands in the app and is not sent later. What a screen that says whether phone notices are on reads.", example = waking_example)]
    Waking,
    #[ask(Reply::Handed(Option<Open<Handed>>))]
    #[tool_query(description = "The batch of notices this network handed to the relay last, by the sending key and its number there, the block of its newest try in at, and how it stands: out while the relay has not answered, over once it took it or said that it never will, failed with why where the relay was down, answered with a fault or was cut off. A failed one is handed again at once and as often as it fails, and no later notice goes before it, so nothing that was to ring is lost while the relay is away. Null before the first. What to read when phones stay quiet though Waking answers a key.", example = handed_example)]
    Handed,
    #[ask(Reply::ToCarry(ToCarry))]
    #[tool_query(description = "To the sending computer alone: of the limit notices after number after, whomever they are to, those that phones are woken for, as the program at the notifications role answers push by its trait. A limit of 0 answers the newest number alone, which the sending computer follows, so that each notice wakes it. Anyone else reads their own notices with that program's ToldSince.", example = to_carry_example)]
    ToCarry { after: u64, limit: u64 },
    #[ask(Reply::Received(Option<Received>))]
    #[tool_query(description = "To the sending computer alone: through which notice a device of the account's showed them last, and which one, so that an alert first gives the person a moment to see it there. Null where none did.", example = received_example)]
    Received { account: u64 },
    #[ask(Reply::MaySend(Open<MaySend>))]
    #[tool_query(description = "What a relay asks before each batch: the key that sends for a linked network, or for this one where link is null, as Sender answers it; the most notices that network may send a day, null for no limit; and what the relay told so far of day, a day of UTC counted from 1970, which is that of this network's newest block.", example = may_send_example)]
    MaySend { link: Option<LinkId> },
    #[ask(Reply::Limits(Open<Limits>))]
    #[tool_query(description = "The most phone notifications a linked network may send a day through the relay this network runs, as SetLimit set it: for_all holds for each of them, null for no limit, but for those in of_one, by their genesis id, which have a number of their own.", example = limits_example)]
    Limits,
    #[ask(Reply::Sent(PageResponse<Open<SentBy>>))]
    #[tool_query(description = "How many phone notifications each linked network sent through the relay this network runs, a page at a time: in total, and in days on each of the last 31 days it sent any, by the day's number in UTC counted from 1970, so that today is the newest block's time divided by 86400000. sent are those handed on to Apple, Google or a browser's service, silent ones such as one that takes a notice down among them; failed those of them that went nowhere though the phone was not gone, as with a token that opens for nobody or a service that refused; kept_back those past the limit, so more than 0 today says that it was reached. The relay tells every five minutes at most, and at once as a network reaches the limit. A network that never sent any is not in the list. To see whether one sends unusually many, compare today with its days before.", example = sent_example)]
    Sent { page: PageRequest },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Authority(Option<Authority>) = 1,
    Devices(PageResponse<Device>),
    Registration(Option<Registration>),
    Routed(Option<Open<Routed>>),
    Registered(Option<Open<Registration>>),
    Cards(PageResponse<Open<Card>>),
    SeenTo(Option<Key>),
    Says(Option<Open<Says>>),
    RouteAsked(Option<Open<RouteAsked>>),
    Waking(Option<Open<Waking>>),
    Handed(Option<Open<Handed>>),
    ToCarry(ToCarry),
    Received(Option<Received>),
    MaySend(Open<MaySend>),
    Limits(Open<Limits>),
    Sent(PageResponse<Open<SentBy>>),
}

fn route_through_example() -> Op {
    Op::RouteThrough {
        network: [7; 32],
        key: [1; 32],
    }
}

fn relay_said_example() -> Op {
    Op::RelaySaid {
        delivery: Delivery {
            to: 1,
            seq: 4,
            result: Ok(Vec::new()),
        },
    }
}

fn ask_over_example() -> Op {
    Op::AskOver { link: 1 }
}

fn set_limit_example() -> Op {
    Op::SetLimit {
        a_day: Some(5_000),
        network: None,
    }
}

fn tally_example() -> Op {
    Op::Tally {
        of: vec![Tallied {
            link: 1,
            day: 20_820,
            counted: Counted {
                sent: 240,
                failed: 3,
                kept_back: 0,
            },
        }],
    }
}

fn may_send_example() -> Query {
    Query::MaySend { link: Some(1) }
}

fn limits_example() -> Query {
    Query::Limits
}

fn sent_example() -> Query {
    Query::Sent {
        page: PageRequest {
            after: None,
            limit: Some(500),
        },
    }
}

fn route_asked_example() -> Query {
    Query::RouteAsked
}

fn waking_example() -> Query {
    Query::Waking
}

fn handed_example() -> Query {
    Query::Handed
}

fn to_carry_example() -> Query {
    Query::ToCarry {
        after: 41,
        limit: 100,
    }
}

fn received_example() -> Query {
    Query::Received { account: 15 }
}

fn set_route_example() -> Op {
    Op::SetRoute {
        route: Some(Routed {
            link: Some(1),
            key: [1; 32],
            relay: RelayAt {
                at: "https://push.example.org".into(),
                key: [3; 32],
                web: Some(vec![4; 65]),
            },
        }),
    }
}

fn enroll_example() -> Op {
    Op::Enroll {
        sender: [1; 32],
        sealed: Sealed::new(vec![]),
    }
}

fn raise_example() -> Op {
    Op::RaiseCard {
        address: ADDRESS.into(),
        asks: ProgressAsk {
            query: 33,
            reply: 25,
        },
        sender: [1; 32],
        sealed: Sealed::new(vec![]),
    }
}

fn lower_example() -> Op {
    Op::LowerCard {
        address: ADDRESS.into(),
    }
}

fn announced_example() -> Op {
    Op::Announced(Announcement {
        n: 1,
        addresses: vec![ADDRESS.into()],
        kind: "progress".into(),
        by: None,
        height: 7,
        text: "task 1961 moved on".into(),
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: Vec::new(),
    })
}

fn cards_example() -> Query {
    Query::Cards {
        account: 15,
        key: vec![1; 32],
        page: PageRequest::default(),
    }
}

fn cards_at_example() -> Query {
    Query::CardsAt {
        address: ADDRESS.into(),
        page: PageRequest::default(),
    }
}

fn routed_example() -> Query {
    Query::Routed
}

fn delegated_example() -> Op {
    Op::Delegated { key: None }
}

fn sender_example() -> Query {
    Query::Sender { link: Some(1) }
}

fn outbound_example() -> Query {
    Query::Outbound
}

fn unregister_example() -> Op {
    Op::Unregister
}

fn signed_example() -> Signed {
    Signed {
        header: crate::Header {
            path: Path::Local {
                network: b"network".to_vec(),
            },
            destination: [3; 32],
            sequence: 1,
            bytes: 0,
            digest: [0; 32],
        },
        signature: vec![],
    }
}

fn send_batch_example() -> Op {
    Op::SendBatch {
        signed: signed_example(),
        body: vec![],
        wakes: vec![],
    }
}

fn drop_devices_example() -> Op {
    Op::DropDevices {
        devices: vec![Retired {
            account: 15,
            key: vec![1; 32],
            sealed: [0; 32],
        }],
    }
}

fn drop_example() -> Op {
    Op::DropCards {
        cards: vec![Retired {
            account: 15,
            key: vec![1; 32],
            sealed: [0; 32],
        }],
    }
}

fn seen_example() -> Op {
    Op::Seen {
        sender: [1; 32],
        sealed: Sealed::new(vec![]),
    }
}

fn drop_seen_example() -> Op {
    Op::DropSeen {
        seen: vec![SeenAt {
            account: 15,
            order: 3,
        }],
    }
}

fn wait_example() -> Op {
    Op::Wait {
        waits: vec![Waiting {
            account: 15,
            through: 42,
        }],
    }
}

fn waited_example() -> Op {
    Op::Waited {
        waits: vec![Waiting {
            account: 15,
            through: 42,
        }],
    }
}

fn seen_to_example() -> Query {
    Query::SeenTo {
        account: 15,
        key: vec![1; 32],
    }
}

fn says_example() -> Query {
    Query::Says { change: 42 }
}

fn devices_example() -> Query {
    Query::Devices {
        account: 15,
        page: PageRequest {
            after: None,
            limit: None,
        },
    }
}

fn registered_example() -> Query {
    Query::Registered {
        account: 15,
        key: vec![1; 32],
    }
}

fn registration_example() -> Query {
    Query::Registration {
        account: 15,
        key: vec![1; 32],
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Revocation {
    Sent { link: LinkId, seq: u64 },
    Disconnected { link: LinkId },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Update {
    pub revocation: Option<Revocation>,
    pub grant: Option<u64>,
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
