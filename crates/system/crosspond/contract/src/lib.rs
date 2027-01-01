//! The crosspond program's interface: what the crosspond role is asked (`crosspond_role`), at the role's
//! tags, and beside it packets, their proofs and settlement, relays and doors, and the room a relay frame
//! keeps for its envelopes.
mod card;
pub mod connect;
pub mod lets;
pub mod offered;
pub mod older;
pub mod rows;
pub mod tools;

pub use ::program::crosspond::{PROTOCOL_ROLES, Version, is_protocol_role};
pub use abi::NetworkId;
pub use abi::carrier::crosspond::{Link, LinkId};
pub use abi::chain::{
    BLOCK_ENVELOPE, BORSH_LENGTH, BORSH_TAG, BORSH_U64, FRAME_ENVELOPE, PROGRAM_ID,
};
use abi::open::{Later, Open};
pub use abi::protocol::Beginning;
pub use abi::prove::{CertificateKind, Header, LONGEST_OP_PROOF, StateProof};
pub use abi::role::halo::{Coordinator, Coordinators};
use abi::{BLOCK_BYTES, BlobId, Refusal};
use awaits_role::{CallBrought, WorkEnd};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use card::{Being, HomeCard};
pub use connect::{
    Allows, Answer, Asked, Asks, Connecting, Connection, LONGEST_WHY, MOST_ASKED, Position, Said,
    Stage, Usable, allows_key, answers, asks_key, refused_key,
};
pub use crosspond_role::{Holder, Listed, Status, Tried, Unlinked};
pub use crosspond_trait::{Carried, Carrying, Delivery, MAX_PAGE, OpenedBy};
pub use identity_role::{AccountNumber, Crossing};
pub use rows::{BEFORE_ROWS, People, Place, ROW_FIELDS, ROWS_HEAD, Row, Rows, people_key};
use std::collections::BTreeMap;

pub const PROVEN_FIELDS: usize = BORSH_U64 + BORSH_LENGTH;
pub const DELIVER_FIELDS: usize = ROWS_HEAD + ROW_FIELDS;

pub const RELAY_FRAME_ROOM: usize =
    BLOCK_ENVELOPE + FRAME_ENVELOPE + PROGRAM_ID + DELIVER_FIELDS + LONGEST_OP_PROOF;

pub fn max_packet(network: &str) -> usize {
    BLOCK_BYTES.saturating_sub(RELAY_FRAME_ROOM.saturating_add(network.len()))
}

pub fn max_landing(network: &str) -> usize {
    max_packet(network).saturating_add(DELIVER_FIELDS + LONGEST_OP_PROOF)
}

pub fn commitment_key(link: LinkId, seq: u64) -> Vec<u8> {
    [b"out/".as_slice(), &link.to_be_bytes(), &seq.to_be_bytes()].concat()
}

pub fn settled_key(link: LinkId, seq: u64) -> Vec<u8> {
    [
        b"settled/".as_slice(),
        &link.to_be_bytes(),
        &seq.to_be_bytes(),
    ]
    .concat()
}

pub fn low_key(link: LinkId, n: u64) -> Vec<u8> {
    [b"low/".as_slice(), &link.to_be_bytes(), &n.to_be_bytes()].concat()
}

pub fn opened_key(link: LinkId) -> Vec<u8> {
    [b"opened/".as_slice(), &link.to_be_bytes()].concat()
}

pub fn relays_key(link: LinkId) -> Vec<u8> {
    [b"relays/".as_slice(), &link.to_be_bytes()].concat()
}

pub fn halos_key() -> Vec<u8> {
    b"halos".to_vec()
}

pub fn meeting_key() -> Vec<u8> {
    b"meeting".to_vec()
}

pub const READS_CARDS: u8 = 1;
pub const READS_CHANGES: u8 = 2;

pub fn reads_key() -> Vec<u8> {
    b"reads".to_vec()
}

pub fn taken_key(link: LinkId) -> Vec<u8> {
    [b"taken/".as_slice(), &link.to_be_bytes()].concat()
}

pub fn closed_key(link: LinkId) -> Vec<u8> {
    [b"closed/".as_slice(), &link.to_be_bytes()].concat()
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Taken {
    pub next_in: u64,
    pub epoch: u64,
    pub validators: Vec<Vec<u8>>,
    pub header: Option<u64>,
    pub low_out: u64,
    pub at: u64,
    pub reported: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stood {
    pub at: u64,
    pub reported: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Letters {
    pub known: Vec<Version>,
    pub met: Option<Version>,
}

pub fn spoken_key(role: &str) -> Vec<u8> {
    [b"spoken/".as_slice(), role.as_bytes(), &[0, 0]].concat()
}

pub fn carriage_key(request: u64) -> Vec<u8> {
    [b"carriages/".as_slice(), &request.to_be_bytes()].concat()
}

pub fn cards_key(link: LinkId, seq: u64) -> Vec<u8> {
    [
        b"cards/".as_slice(),
        &link.to_be_bytes(),
        &seq.to_be_bytes(),
    ]
    .concat()
}

pub fn cards_room(network: &str, packet: usize) -> usize {
    let carded = packet
        .saturating_add(ROW_FIELDS)
        .saturating_add(LONGEST_OP_PROOF);
    max_packet(network).saturating_sub(carded)
}

pub type Cards = Vec<(AccountNumber, HomeCard)>;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Packet {
    pub source: LinkId,
    pub destination: LinkId,
    pub seq: u64,
    pub from: AccountNumber,
    pub name: String,
    pub via: Option<String>,
    pub port: String,
    pub op: Vec<u8>,
    pub sent: u64,
    pub deadline: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Proven {
    pub packet: Packet,
    pub proof: StateProof,
}

/// A packet with the cards of the accounts it carries, each proven under the sender's crosspond root.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Carded {
    pub proven: Proven,
    pub cards: Cards,
    pub proof: StateProof,
}

/// The picture a waiting card of account names, as the blob of its kind and bytes.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Picture {
    pub account: AccountNumber,
    pub kind: String,
    pub body: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Ack {
    pub seq: u64,
    pub result: Result<Vec<u8>, Refusal>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Receipt {
    pub seq: u64,
    pub result: Option<Result<Vec<u8>, Refusal>>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Settled {
    pub source: LinkId,
    pub destination: LinkId,
    pub seq: u64,
    pub packet: [u8; 32],
    pub result: Result<Vec<u8>, Refusal>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ProvenAck {
    pub settled: Settled,
    pub proof: StateProof,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Acked {
    pub height: u64,
    pub header: Option<Header>,
    pub acks: Vec<ProvenAck>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ProvenLow {
    pub n: u64,
    pub proof: StateProof,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Door {
    pub roles: Vec<String>,
    pub welcome: Option<Welcome>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Welcome {
    pub role: String,
    pub op: Vec<u8>,
}

/// The op that greets each network the door lets in, whole: it goes to the program filling `role`, and
/// ends with a link, 0 here, where the newcomer's is put. The door keeps it as its [`Welcome`].
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Greeting {
    pub role: String,
    pub op: Vec<u8>,
}

/// A halo running a network's crosspond placement, reached at `at`: under `Relays` the
/// other network's for a link, under `Halos` this network's own.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Relay {
    pub key: Vec<u8>,
    pub at: String,
}

/// A row a network tells each link until the link's other end proves it took it: how it reads
/// packets, where its nodes meet and which halos relay for it, proven under its crosspond root.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum StandingRow {
    Reads {
        level: u8,
        proof: StateProof,
    } = 0,
    Meeting {
        meeting: Coordinators,
        proof: StateProof,
    } = 1,
    Halos {
        halos: Vec<Relay>,
        proof: StateProof,
    } = 2,
}

/// Which of a link's letters did not get through: those this end writes, for a reason of either end or
/// because every computer of the other end is away, or those it reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Way {
    Writing = 0,
    Reading = 1,
    Away = 2,
}

/// One blob this network asked a linked network for: the link, the protocol role whose offer it
/// names, the blob and its length, the program that asked with what it is told, and where it stands.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Carriage {
    pub link: LinkId,
    pub port: String,
    pub blob: BlobId,
    pub len: u64,
    pub program: String,
    pub told: Option<Vec<u8>>,
    pub state: Carrying,
}

/// A linked network's request, proven under its crosspond root at height, that a halo of this
/// network serves to the halo that claimed it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Asking {
    pub request: u64,
    pub carriage: Carriage,
    pub height: u64,
    pub header: Option<Header>,
    pub proof: StateProof,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Opened {
    pub network: NetworkId,
    pub peer: Option<LinkId>,
    pub validators: [u8; 32],
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    Open {
        network: NetworkId,
        name: String,
        epoch_length: u64,
        epoch: u64,
        kind: CertificateKind,
        validators: Vec<Vec<u8>>,
        peer: Option<LinkId>,
    } = 0,
    Repin {
        link: LinkId,
        epoch: u64,
        kind: CertificateKind,
        validators: Vec<Vec<u8>>,
    } = 1,
    Close {
        link: LinkId,
    } = 2,
    Port {
        role: String,
        from: Vec<LinkId>,
    } = 3,
    Send {
        to: LinkId,
        port: String,
        op: Vec<u8>,
        deadline: Option<u64>,
    } = 4,
    SendFor {
        to: LinkId,
        port: String,
        op: Vec<u8>,
        deadline: Option<u64>,
        account: AccountNumber,
        told: Option<Vec<u8>>,
    } = 5,
    Header {
        link: LinkId,
        header: Header,
    } = 7,
    DeliverProven {
        link: LinkId,
        height: u64,
        header: Option<Header>,
        low: Option<ProvenLow>,
        packets: Vec<Proven>,
    } = 9,
    Hold {
        holder: Holder,
    } = 10,
    Acked {
        link: LinkId,
        acked: Acked,
    } = 11,
    Relays {
        link: LinkId,
        relays: Vec<Relay>,
    } = 12,
    Join {
        network: NetworkId,
        name: String,
        genesis: u64,
        epoch_length: u64,
        header: Header,
        peer: LinkId,
        opened: StateProof,
        halos: Vec<Relay>,
        halos_proof: StateProof,
    } = 13,
    Door {
        door: Option<Door>,
    } = 14,
    Confirm {
        link: LinkId,
        peer: LinkId,
        header: Header,
        opened: StateProof,
    } = 15,
    Halos {
        halos: Vec<Relay>,
    } = 16,
    Genesis {
        time: u64,
        epoch_length: u64,
    } = 17,
    Link {
        network: NetworkId,
    } = 18,
    Introduce {
        invitation: Invitation,
    } = 19,
    Connect {
        approval: u64,
    } = 20,
    Discovered {
        attempt: Attempt,
        header: Header,
        halos: Vec<Relay>,
        proof: StateProof,
    } = 21,
    DiscoveryFailed {
        attempt: Attempt,
        why: String,
    } = 22,
    SendAbout {
        to: LinkId,
        port: String,
        op: Vec<u8>,
        deadline: Option<u64>,
        account: AccountNumber,
        told: Option<Vec<u8>>,
        about: Vec<AccountNumber>,
    } = 23,
    DeliverCarded {
        link: LinkId,
        height: u64,
        header: Option<Header>,
        low: Option<ProvenLow>,
        packets: Vec<Carded>,
    } = 24,
    PeerReads {
        link: LinkId,
        height: u64,
        header: Option<Header>,
        level: u8,
        proof: StateProof,
    } = 25,
    DeliverPictures {
        link: LinkId,
        pictures: Vec<Picture>,
    } = 26,
    Spoken {
        role: String,
    } = 27,
    Heard {
        link: LinkId,
        role: String,
        versions: Vec<Version>,
        height: u64,
        header: Option<Header>,
        proof: StateProof,
    } = 28,
    Offer {
        link: LinkId,
        port: String,
        blobs: Vec<(BlobId, u64)>,
    } = 29,
    Withdraw {
        link: LinkId,
        port: String,
        blobs: Vec<BlobId>,
    } = 30,
    Request {
        link: LinkId,
        port: String,
        blob: BlobId,
        len: u64,
        told: Option<Vec<u8>>,
    } = 31,
    Claim {
        request: u64,
    } = 32,
    Serve {
        link: LinkId,
        fetcher: Vec<u8>,
        asking: Asking,
    } = 33,
    Received {
        request: u64,
    } = 34,
    Failed {
        request: u64,
        why: String,
    } = 35,
    Cancel {
        request: u64,
    } = 36,
    Said {
        link: LinkId,
        role: String,
        versions: Vec<Version>,
    } = 37,
    Unspoken {
        link: LinkId,
        role: String,
    } = 38,
    Period {
        link: LinkId,
        period: Option<u64>,
    } = 39,
    Meet = 40,
    Meets {
        link: LinkId,
        height: u64,
        header: Option<Header>,
        meeting: Coordinators,
        proof: StateProof,
    } = 41,
    Reported {
        link: LinkId,
        height: u64,
        header: Option<Header>,
        taken: Taken,
        proof: StateProof,
    } = 42,
    Letters {
        link: LinkId,
        known: Vec<Version>,
        met: Option<Version>,
    } = 43,
    Written {
        link: LinkId,
        reported: Option<u64>,
    } = 44,
    Learn {
        link: LinkId,
        role: String,
    } = 45,
    Recorded {
        link: LinkId,
        version: Version,
        record: String,
    } = 46,
    Unrecorded {
        link: LinkId,
        version: Version,
    } = 47,
    Stands {
        link: LinkId,
        height: u64,
        header: Option<Header>,
        rows: Vec<StandingRow>,
    } = 48,
    Stand {
        link: LinkId,
    } = 49,
    Stuck {
        link: LinkId,
        way: Way,
        why: Option<String>,
    } = 50,
    Closed {
        link: LinkId,
        height: u64,
        header: Option<Header>,
        proof: StateProof,
    } = 51,
    End {
        link: LinkId,
    } = 52,
    Told {
        link: LinkId,
        newest: Version,
    } = 53,
    Later {
        message: u64,
    } = 54,
    Settle {
        message: u64,
        result: Result<Vec<u8>, Refusal>,
    } = 55,
    Watch {
        link: LinkId,
        port: String,
        told: Vec<u8>,
    } = 56,
    Wrote {
        link: LinkId,
        letter: [u8; 32],
        stood: Option<Stood>,
    } = 57,
    Rows {
        link: LinkId,
        rows: Rows,
    } = 58,
    ServeRows {
        link: LinkId,
        fetcher: Vec<u8>,
        rows: Rows,
    } = 59,
    BringCard {
        account: AccountNumber,
        after: Option<LinkId>,
    } = 60,
    BringCards {
        link: LinkId,
        after: Option<AccountNumber>,
    } = 61,
    CarryOn = 62,
    Run {
        link: LinkId,
        seq: u64,
        packet: [u8; 32],
        account: AccountNumber,
        port: String,
        op: Vec<u8>,
    } = 63,
    Ended {
        link: LinkId,
        seq: u64,
        packet: [u8; 32],
        brought: CallBrought,
    } = 64,
    JoinFounded {
        network: NetworkId,
        name: String,
        genesis: u64,
        beginning: Beginning,
        links: Vec<Header>,
        header: Header,
        peer: LinkId,
        opened: StateProof,
        halos: Vec<Relay>,
        halos_proof: StateProof,
    } = 65,
    Reach {
        network: NetworkId,
        origin: String,
    } = 66,
    Seek {
        network: NetworkId,
    } = 67,
    CloseAll = 68,
    Decide {
        network: NetworkId,
        decision: Decision,
    } = 69,
    OpenDoor {
        roles: Vec<String>,
        greeting: Option<Greeting>,
    } = 70,
    OpenLike {
        role: String,
        like: Vec<String>,
    } = 71,
    Unpaired {
        link: LinkId,
    } = 128,
    SetDoor {
        door: Position,
    } = 129,
    ConnectWith {
        address: String,
        roles: Vec<String>,
        why: String,
    } = 130,
    Accept {
        network: NetworkId,
        roles: Vec<String>,
        asked: Option<u64>,
    } = 131,
    Refuse {
        network: NetworkId,
    } = 132,
    AskToJoin {
        network: NetworkId,
        name: String,
        genesis: u64,
        beginning: Beginning,
        links: Vec<Header>,
        header: Header,
        peer: LinkId,
        opened: StateProof,
        halos: Vec<Relay>,
        halos_proof: StateProof,
        asks: Asks,
        asks_proof: StateProof,
    } = 133,
    /// What the network this one connects with proves of itself. Its `beginning` names no validators
    /// where its id proves none.
    Founded {
        network: NetworkId,
        name: String,
        genesis: u64,
        beginning: Beginning,
        links: Vec<Header>,
        header: Header,
        halos: Vec<Relay>,
        halos_proof: StateProof,
    } = 134,
    /// The other network keeps this one out: `refused`, the bytes of the row it proves that by.
    Declined {
        link: LinkId,
        header: Header,
        refused: Vec<u8>,
        proof: StateProof,
    } = 135,
    Unreached {
        network: NetworkId,
        attempt: u64,
        why: String,
    } = 136,
    Decline {
        network: NetworkId,
        asked: u64,
    } = 137,
    AskOwners {
        network: NetworkId,
        asked: u64,
    } = 138,
    Voted {
        network: NetworkId,
        asked: u64,
        brought: CallBrought,
    } = 139,
    LookAgain {
        network: NetworkId,
    } = 140,
}

/// What a network decides about another by its id, whether a link to it is open or not yet.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Decision {
    Take {
        role: String,
        welcome: Option<Vec<u8>>,
    } = 0,
    StopTaking {
        role: String,
    } = 1,
    Part = 2,
}

/// How this network is tied to another, by that network's id: the newest open link the tie runs over,
/// none while no such link is open.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Tie {
    pub open: Option<LinkId>,
}

/// How a role stands with another network: the newest open link its packets for that role are taken
/// over, whatever opened it to them (`Decide`, a port, the door or the role's own program), and whether
/// it is decided to take them over each link to it, this one and any later.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RoleFrom {
    pub open: Option<LinkId>,
    pub decided: bool,
}

impl Op {
    pub fn joins(&self) -> Option<(NetworkId, LinkId)> {
        match self {
            Op::Join { network, peer, .. }
            | Op::JoinFounded { network, peer, .. }
            | Op::AskToJoin { network, peer, .. } => Some((*network, *peer)),
            _ => None,
        }
    }
}

/// What one network's crosspond says to the other's of a packet the other sent it, by the packet's
/// number: the op of a packet to the crosspond role that names that role as its `via`. A network whose
/// crosspond knows no such word takes the packet and passes it over.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Word {
    /// Its answer, which comes next, is not its end.
    GoesOn { seq: u64 } = 0,
    /// How it ended; `link` is a whole duck:// link, and `data` stays on the network it ended on.
    Ended { seq: u64, outcome: Open<WorkEnd> } = 1,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Invitation {
    pub network: NetworkId,
    pub origin: String,
    pub asker: AccountNumber,
    pub signer: AccountNumber,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Introduction {
    pub invitation: Invitation,
    pub since: u64,
    pub discovery: Discovery,
}

/// The link the vote asked for to a network the founding offered, until it is open: the public node
/// asked who speaks for that network, the number of the newest attempt to open it, which each `Reach`
/// and each `Seek` takes anew, and why that one opened no link, or none while it is under way.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Reaching {
    pub origin: String,
    pub attempt: u64,
    pub why: Option<String>,
}

/// Announced at a packet that waits because every computer of the other network is away.
pub const AWAY_KIND: &str = "away";

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Attempt {
    pub approval: u64,
    pub number: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Discovery {
    Offered,
    Requested(Attempt),
    Failed { attempt: Attempt, why: String },
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Ask,
)]
#[ask(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Link(Option<Link>))]
    Link { link: LinkId } = 0,
    #[ask(Reply::Receipts(Vec<Receipt>))]
    Receipts { from: LinkId, after: u64 } = 2,
    #[ask(Reply::Status(Option<Status>))]
    Status { to: LinkId, seq: u64 } = 3,
    #[ask(Reply::Ports(BTreeMap<String, Vec<LinkId>>))]
    Ports = 4,
    #[ask(Reply::Home(NetworkId))]
    Home = 7,
    #[ask(Reply::Linked { links: Vec<LinkId>, next: Option<LinkId> })]
    Linked {
        name: String,
        after: Option<LinkId>,
        limit: Option<u32>,
    } = 8,
    #[ask(Reply::Holder(Holder))]
    Holder = 9,
    #[ask(Reply::Relays { relays: Vec<(LinkId, Vec<Relay>)>, next: Option<LinkId> })]
    Relays {
        after: Option<LinkId>,
        limit: Option<u32>,
    } = 11,
    #[ask(Reply::Low(Option<u64>))]
    Low { to: LinkId } = 12,
    #[ask(Reply::Door(Option<Door>))]
    Door = 13,
    #[ask(Reply::Linked { links: Vec<LinkId>, next: Option<LinkId> })]
    To {
        network: NetworkId,
        after: Option<LinkId>,
        limit: Option<u32>,
    } = 14,
    #[ask(Reply::Halos(Vec<Relay>))]
    Halos = 15,
    #[ask(Reply::Offered { offered: Vec<Anchor>, next: Option<NetworkId> })]
    Offered {
        after: Option<NetworkId>,
        limit: Option<u32>,
    } = 16,
    #[ask(Reply::Genesis(Option<Genesis>))]
    Genesis = 17,
    #[ask(Reply::Outbound { packets: Vec<Packet>, next: Option<u64> })]
    Outbound {
        to: LinkId,
        after: u64,
        limit: Option<u32>,
    } = 18,
    #[ask(Reply::Introduction(Option<Introduction>))]
    Introduction = 19,
    #[ask(Reply::PeerReads(Option<u8>))]
    PeerReads { link: LinkId } = 20,
    #[ask(Reply::Cards(Option<Cards>))]
    Cards { to: LinkId, seq: u64 } = 21,
    #[ask(Reply::Waiting { waiting: Vec<(AccountNumber, BlobId)>, next: Option<AccountNumber> })]
    Waiting {
        link: LinkId,
        after: Option<AccountNumber>,
        limit: Option<u32>,
    } = 22,
    #[ask(Reply::Spoken(Option<Vec<Version>>))]
    Spoken { role: String } = 23,
    #[ask(Reply::Spoken(Option<Vec<Version>>))]
    Speaking { role: String } = 24,
    #[ask(Reply::Spoken(Option<Vec<Version>>))]
    Heard { link: LinkId, role: String } = 25,
    #[ask(Reply::Offers { offers: Vec<(BlobId, u64)>, next: Option<BlobId> })]
    Offers {
        link: LinkId,
        port: String,
        after: Option<BlobId>,
        limit: Option<u32>,
    } = 26,
    #[ask(Reply::Carriage(Option<Carriage>))]
    Carriage { request: u64 } = 27,
    #[ask(Reply::Carriages { carriages: Vec<(u64, Carriage)>, next: Option<u64> })]
    Open {
        after: Option<u64>,
        limit: Option<u32>,
    } = 28,
    #[ask(Reply::Carriages { carriages: Vec<(u64, Carriage)>, next: Option<u64> })]
    Claimed {
        key: Vec<u8>,
        after: Option<u64>,
        limit: Option<u32>,
    } = 29,
    #[ask(Reply::Trust(Option<TrustPeriod>))]
    Trust { link: LinkId } = 30,
    #[ask(Reply::Delegated(Option<LinkId>))]
    Delegated { message: u64, port: String } = 31,
    #[ask(Reply::Meeting(Option<Coordinators>))]
    Meeting = 32,
    #[ask(Reply::Meeting(Option<Coordinators>))]
    Meets { link: LinkId } = 33,
    #[ask(Reply::Letters(Option<Letters>))]
    Letters { link: LinkId } = 34,
    #[ask(Reply::Hears { hears: Vec<(String, Hears)>, next: Option<String> })]
    Hears {
        link: LinkId,
        after: Option<String>,
        limit: Option<u32>,
    } = 35,
    #[ask(Reply::Record(Option<String>))]
    Record { role: String, version: Version } = 36,
    #[ask(Reply::Hosts { hosts: Vec<Host>, next: Option<Vec<u8>> })]
    Hosts {
        after: Option<Vec<u8>>,
        limit: Option<u32>,
    } = 37,
    #[ask(Reply::Linked { links: Vec<LinkId>, next: Option<LinkId> })]
    Takes {
        role: String,
        after: Option<LinkId>,
        limit: Option<u32>,
    } = 38,
    #[ask(Reply::Receipted { receipts: Vec<Receipt>, next: Option<u64> })]
    Receipted {
        from: LinkId,
        after: u64,
        limit: Option<u32>,
    } = 39,
    #[ask(Reply::Ported { ports: Vec<(String, Vec<LinkId>)>, next: Option<String> })]
    Ported {
        after: Option<String>,
        limit: Option<u32>,
    } = 40,
    #[ask(Reply::Links { links: Vec<Listed>, next: Option<LinkId> })]
    Links {
        after: Option<LinkId>,
        limit: Option<u32>,
    } = 41,
    #[ask(Reply::EveryLink(Option<EveryLink>))]
    EveryLink { role: String } = 42,
    #[ask(Reply::Reaching(Option<Reaching>))]
    Reaching { network: NetworkId } = 43,
    #[ask(Reply::Linked { links: Vec<LinkId>, next: Option<LinkId> })]
    Untold {
        after: Option<LinkId>,
        limit: Option<u32>,
    } = 44,
    #[ask(Reply::Called(Option<String>))]
    Called { link: LinkId } = 45,
    #[ask(Reply::Linked { links: Vec<LinkId>, next: Option<LinkId> })]
    LinkedAs {
        called: String,
        after: Option<LinkId>,
        limit: Option<u32>,
    } = 46,
    #[ask(Reply::OpenedBy(Option<OpenedBy>))]
    OpenedBy { link: LinkId, role: String } = 47,
    #[ask(Reply::RoleFrom(RoleFrom))]
    RoleFrom { network: NetworkId, role: String } = 48,
    #[ask(Reply::LinkedWith(Option<Tie>))]
    LinkedWith { network: NetworkId } = 49,
    #[ask(Reply::Unlinked(Option<Open<Unlinked>>))]
    Unlinked { network: NetworkId } = 50,
    #[ask(Reply::Position(Position))]
    Position = 51,
    #[ask(Reply::Connections { connections: Vec<Connection>, next: Option<NetworkId> })]
    Connections {
        after: Option<NetworkId>,
        limit: Option<u32>,
    } = 52,
    #[ask(Reply::Connections { connections: Vec<Connection>, next: Option<NetworkId> })]
    Asking {
        after: Option<NetworkId>,
        limit: Option<u32>,
    } = 53,
    #[ask(Reply::KeptOut { networks: Vec<(NetworkId, String)>, next: Option<NetworkId> })]
    KeptOut {
        after: Option<NetworkId>,
        limit: Option<u32>,
    } = 54,
    #[ask(Reply::Address(Option<String>))]
    Address = 55,
    #[ask(Reply::Usable(Vec<Usable>))]
    Usable = 56,
    #[ask(Reply::Connection(Option<Box<Connection>>))]
    Connection { network: NetworkId } = 57,
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    LinkPreviews(::store::labels::LinkPreviews) = 58,
    #[ask(Reply::LinkActions(Vec<::program::preview::LinkAction>))]
    LinkActions {
        path: Vec<String>,
        reader: AccountNumber,
    } = 59,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Link(Option<Link>) = 0,
    Receipts(Vec<Receipt>) = 2,
    Status(Option<Status>) = 3,
    Ports(BTreeMap<String, Vec<LinkId>>) = 4,
    Home(NetworkId) = 7,
    Linked {
        links: Vec<LinkId>,
        next: Option<LinkId>,
    } = 8,
    Holder(Holder) = 9,
    Relays {
        relays: Vec<(LinkId, Vec<Relay>)>,
        next: Option<LinkId>,
    } = 11,
    Low(Option<u64>) = 12,
    Door(Option<Door>) = 13,
    Halos(Vec<Relay>) = 15,
    Offered {
        offered: Vec<Anchor>,
        next: Option<NetworkId>,
    } = 16,
    Genesis(Option<Genesis>) = 17,
    Outbound {
        packets: Vec<Packet>,
        next: Option<u64>,
    } = 18,
    Introduction(Option<Introduction>) = 19,
    PeerReads(Option<u8>) = 20,
    Cards(Option<Cards>) = 21,
    Waiting {
        waiting: Vec<(AccountNumber, BlobId)>,
        next: Option<AccountNumber>,
    } = 22,
    Spoken(Option<Vec<Version>>) = 23,
    Offers {
        offers: Vec<(BlobId, u64)>,
        next: Option<BlobId>,
    } = 26,
    Carriage(Option<Carriage>) = 27,
    Carriages {
        carriages: Vec<(u64, Carriage)>,
        next: Option<u64>,
    } = 28,
    Trust(Option<TrustPeriod>) = 30,
    Delegated(Option<LinkId>) = 31,
    Meeting(Option<Coordinators>) = 32,
    Letters(Option<Letters>) = 33,
    Hears {
        hears: Vec<(String, Hears)>,
        next: Option<String>,
    } = 34,
    Record(Option<String>) = 35,
    Hosts {
        hosts: Vec<Host>,
        next: Option<Vec<u8>>,
    } = 36,
    Receipted {
        receipts: Vec<Receipt>,
        next: Option<u64>,
    } = 37,
    Ported {
        ports: Vec<(String, Vec<LinkId>)>,
        next: Option<String>,
    } = 38,
    Links {
        links: Vec<Listed>,
        next: Option<LinkId>,
    } = 39,
    EveryLink(Option<EveryLink>) = 40,
    Reaching(Option<Reaching>) = 41,
    Called(Option<String>) = 42,
    OpenedBy(Option<OpenedBy>) = 43,
    RoleFrom(RoleFrom) = 44,
    LinkedWith(Option<Tie>) = 45,
    Unlinked(Option<Open<Unlinked>>) = 46,
    Position(Position) = 47,
    Connections {
        connections: Vec<Connection>,
        next: Option<NetworkId>,
    } = 48,
    KeptOut {
        networks: Vec<(NetworkId, String)>,
        next: Option<NetworkId>,
    } = 49,
    Address(Option<String>) = 50,
    Usable(Vec<Usable>) = 51,
    Connection(Option<Box<Connection>>) = 52,
    LinkPreviews(::store::labels::Labels) = 53,
    LinkActions(Vec<::program::preview::LinkAction>) = 54,
}

/// A protocol role that `program`, which fills it, takes from every linked network by its own code
/// (`program::crosspond::EveryLink`), and `told`, the op of its own it hears of a link by.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct EveryLink {
    pub program: program::ProgramId,
    pub told: Vec<u8>,
}

/// A halo that is named in `Halos`, that runs crosspond, or both: with both it speaks for this
/// network on its links, and with one alone it does not.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Host {
    pub key: Vec<u8>,
    pub named: bool,
    pub runs: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Hears {
    pub waiting: bool,
    pub unspoken: bool,
    pub height: Option<u64>,
    pub versions: Vec<Version>,
    pub recording: Vec<Version>,
    pub unrecorded: Vec<Version>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct TrustPeriod {
    pub period: Option<u64>,
    pub since: Option<u64>,
}

pub const PROGRAM: &str = "crosspond";

pub const RELAY_LANE: &str = "crosspond/relay";

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Founding {
    pub epoch_length: Option<u64>,
    pub links: Vec<Anchor>,
    pub offered: Vec<Anchor>,
    /// None where whoever founds the network says nothing of it, and the door is shut.
    pub door: Later<Option<Position>>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Anchor {
    pub network: NetworkId,
    pub name: String,
    pub epoch_length: u64,
    pub epoch: u64,
    pub kind: CertificateKind,
    pub validators: Vec<Vec<u8>>,
    pub relays: Vec<Relay>,
    pub ports: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Genesis {
    pub name: String,
    pub time: u64,
    pub epoch_length: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Changed {
    pub to: LinkId,
    pub seq: u64,
    pub status: Status,
}

/// The crosspond program as its callers speak to it.
pub struct Contract;

impl program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(::program::abi::role::CROSSPOND);
    const RETURNS: &'static [::program::schema::Return] =
        <tools::Ops as ::program::tools::Described>::RETURNS;
}
