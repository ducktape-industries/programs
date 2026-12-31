//! What crosspond keeps: this network's id, each link by its handle and the links by name and by
//! network, the packets owed over each link with their status and its acks' low-water mark,
//! receipts and settled rows of packets taken, each link's relays, the runs whose
//! replies settle, the ops owed back on acks, what each link opened to, what becomes of a network
//! nobody here named, what each network may use here and what it lets this one use, the networks kept
//! out, those that ask and wait with the request before this one's people, those this one connects
//! with and what it asked them, the greetings no link has had yet,
//! this network's own halos, its genesis name and time and what its genesis block says it began
//! with, the links its founding offered, the packet
//! shape this network reads and each peer proved it reads, the cards committed beside packets, and
//! the cards taken from each link that wait for their pictures, the protocol versions each
//! protocol role speaks here, the roles their programs take from every link, those an earlier build
//! kept as told and those each link proved it speaks at the height proven, the roles still to hear and
//! those a link answered it speaks none of, the blobs offered over each link, and each blob requested
//! from a link with the halo that claimed it, the requests served, how long each link trusts its set,
//! the coordinators this network's nodes meet at and those each link proved its own meet at, and
//! where each end of each link stands: this end's own and the other end's as it proved it, and the
//! letter formats each link's other end said it knows and the newest this end told it, and each
//! protocol version's record with those awaited from each link and those a link answered it holds
//! none of, since when each link is told this network's reads, meeting and halos and since when what
//! its roles speak, the height each link proved its own halos at, why each halo's letters of a link
//! are not written and why the last one read was not taken whole, the last letter each halo wrote
//! over each link, the links looked at again as an epoch opens and when that is next, since when this
//! end's standing holds where it was said anew and which links said
//! theirs again, the requests each link still owes an end, the links closed here with those whose
//! other end has not said it closed too, the programs to tell when a link closes, the height each
//! row a link waits for was written at, the work a caller waits for the end of, the packets sent whose
//! op goes on after its answer, the ends that came before their answer, the answers held until a
//! sender's network knows that, and the halos the holder named, of which this network's own halos are
//! those that run crosspond.
use abi::open::Open;
use abi::{BlobId, Refusal};
use awaits_role::WorkEnd;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Indexed, Item, Map, Set};

use crate::admit::Pairing;
use crate::rules::holders::Card;
use crate::{
    Allows, Anchor, Asks, Carriage, CertificateKind, Connecting, Genesis, Holder, LinkId,
    NetworkId, Opened, Packet, Position, Relay, Settled, Status, Version,
};

#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub(crate) struct Trusted {
    pub(crate) epoch: u64,
    pub(crate) validators: Vec<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub(crate) struct Accepted {
    pub(crate) height: u64,
    pub(crate) root: [u8; 32],
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub(crate) struct LinkRow {
    pub(crate) network: NetworkId,
    pub(crate) peer: Option<LinkId>,
    pub(crate) name: String,
    pub(crate) epoch_length: u64,
    pub(crate) kind: CertificateKind,
    pub(crate) trusted: Trusted,
    pub(crate) header: Option<Accepted>,
    pub(crate) next_in: u64,
    pub(crate) next_out: u64,
    pub(crate) refused: Option<String>,
    pub(crate) closed: bool,
    pub(crate) asked: Option<u64>,
}

/// A join that waits for a yes, kept as it was checked, so that the yes opens its link at once.
#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub(crate) struct Knock {
    pub(crate) row: LinkRow,
    pub(crate) relays: Vec<Relay>,
    pub(crate) pairing: Pairing,
    pub(crate) since: u64,
    pub(crate) asks: Asks,
}

/// What this network's people have yet to answer about another one.
#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub(crate) struct Request {
    pub(crate) asked: u64,
    pub(crate) roles: Vec<String>,
    pub(crate) since: u64,
    pub(crate) card: Option<Card>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub(crate) struct Heard {
    pub(crate) height: u64,
    pub(crate) versions: Vec<Version>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub(crate) struct Wrote {
    pub(crate) letter: [u8; 32],
    pub(crate) at: Option<u64>,
    pub(crate) height: u64,
}

/// The next look at the links that wait on their other end, and the link its page goes on after.
#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub(crate) struct Look {
    pub(crate) at: u64,
    pub(crate) after: Option<LinkId>,
}

pub(crate) type Taken = Option<Result<Vec<u8>, Refusal>>;

#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub(crate) enum Step {
    Issuing {
        port: String,
        op: Vec<u8>,
    },
    Running,
    IssuingFor {
        port: String,
        op: Vec<u8>,
    },
    RunningFor {
        port: String,
    },
    RunningAt {
        port: String,
    },
    /// Run by a call of crosspond's own, which settles the packet itself.
    Called,
}

/// A packet's answer held until its sender's network took the word that its end is yet to come.
#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub(crate) struct Unanswered {
    pub(crate) seq: u64,
    pub(crate) packet: [u8; 32],
    pub(crate) answer: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub(crate) struct Parked {
    pub(crate) key: (LinkId, u64),
    pub(crate) packet: [u8; 32],
    pub(crate) step: Step,
}

pub(crate) const HOME: Item<NetworkId> = Item::new("home");
pub(crate) const HOLDER: Item<Holder> = Item::new("holder");
pub(crate) const NEXT_LINK: Item<LinkId> = Item::new("next-link");
pub(crate) const LINKS: Map<LinkId, LinkRow> = Map::new("links/");
pub(crate) const LINKED: Set<(String, LinkId)> = Set::new("by-name/");
pub(crate) const TO: Set<(NetworkId, LinkId)> = Set::new("by-network/");
pub(crate) const OPEN_TO: Set<(NetworkId, LinkId)> = Set::new("open-to/");
pub(crate) const OPEN_NOTED: Indexed = Indexed::new("open-to-noted");
pub(crate) const CALLED_HERE: Map<NetworkId, String> = Map::new("called-here/");
pub(crate) const BY_CALLED: Map<String, NetworkId> = Map::new("by-called/");
pub(crate) const CALLED_WHOLE: Indexed = Indexed::new("called-here-whole");
pub(crate) const PAIRED: Map<(NetworkId, LinkId, [u8; 32]), LinkId> = Map::new("paired/");
pub(crate) const OUTBOX: Map<(LinkId, u64), Packet> = Map::new("out/");
pub(crate) const STATUSES: Map<(LinkId, u64), Status> = Map::new("statuses/");
pub(crate) const SENT: Set<(LinkId, abi::AccountNumber, u64)> = Set::new("sent/");
pub(crate) const RECEIPTS: Map<(LinkId, u64), Taken> = Map::new("receipts/");
pub(crate) const SETTLED_AT: Map<(LinkId, u64), u64> = Map::new("settled-at/");
pub(crate) const SETTLED: Map<(LinkId, u64), Settled> = Map::new("settled/");
pub(crate) const LOWS: Set<(LinkId, u64)> = Set::new("low/");
pub(crate) const PRUNED: Map<LinkId, u64> = Map::new("pruned-below/");
pub(crate) const POSITION: Item<Position> = Item::new("position");
pub(crate) const ALLOWS: Map<NetworkId, Allows> = Map::new("allows/");
pub(crate) const THEIRS: Map<NetworkId, (u64, Allows)> = Map::new("theirs/");
pub(crate) const CHOSEN: Set<NetworkId> = Set::new("chosen/");
pub(crate) const REFUSED: Map<NetworkId, String> = Map::new("refused/");
pub(crate) const KNOCKS: Map<NetworkId, Knock> = Map::new("knocks/");
pub(crate) const REQUESTS: Map<NetworkId, Request> = Map::new("requests/");
pub(crate) const NEXT_REQUEST: Item<u64> = Item::new("next-request");
pub(crate) const LINE: Map<u64, NetworkId> = Map::new("line/");
pub(crate) const CONNECTING: Map<NetworkId, Connecting> = Map::new("connecting/");
pub(crate) const ASKS: Map<NetworkId, Asks> = Map::new("asks/");
pub(crate) const WELCOMES: Map<(NetworkId, String), Vec<u8>> = Map::new("welcomes/");
pub(crate) const CLOSING: Item<()> = Item::new("closing");
pub(crate) const RELAYS: Map<LinkId, Vec<Relay>> = Map::new("relays/");
pub(crate) const REPLIES: Map<(String, u64), Parked> = Map::new("replies/");
pub(crate) const LATER: Set<u64> = Set::new("later/");
pub(crate) const CALLED: Set<Vec<u8>> = Set::new("called/");
pub(crate) const GOES_ON: Set<(LinkId, u64)> = Set::new("goes-on/");
pub(crate) const ENDED_FIRST: Map<(LinkId, u64), WorkEnd> = Map::new("ended-first/");
pub(crate) const UNANSWERED: Map<(LinkId, u64), Unanswered> = Map::new("unanswered/");
pub(crate) const TOLD: Map<(LinkId, u64), Vec<u8>> = Map::new("tells/");
pub(crate) const OPENED: Map<LinkId, Opened> = Map::new("opened/");
pub(crate) const HALOS: Item<Vec<Relay>> = Item::new("halos");
pub(crate) const NAMED: Item<Vec<Relay>> = Item::new("named");
pub(crate) const MEETING: Item<crate::Coordinators> = Item::new("meeting");
pub(crate) const MEETS: Map<LinkId, crate::Coordinators> = Map::new("meets/");
pub(crate) const TAKEN: Map<LinkId, crate::Taken> = Map::new("taken/");
pub(crate) const REPORTED: Map<LinkId, (u64, crate::Taken)> = Map::new("reported/");
pub(crate) const LETTERS: Map<LinkId, crate::Letters> = Map::new("letters/");
pub(crate) const WRITTEN: Map<LinkId, Option<u64>> = Map::new("written/");
pub(crate) const WROTE: Map<(LinkId, Vec<u8>), Wrote> = Map::new("wrote/");
pub(crate) const AGAIN: Map<LinkId, u64> = Map::new("looked-again/");
pub(crate) const NEXT_LOOK: Item<Look> = Item::new("next-look");
pub(crate) const STOOD: Map<LinkId, u64> = Map::new("stood/");
pub(crate) const REPEATED: Set<LinkId> = Set::new("repeated/");
pub(crate) const GENESIS: Item<Genesis> = Item::new("genesis");
pub(crate) const BEGINNING: Item<crate::Beginning> = Item::new("beginning");
pub(crate) const OFFERED: Map<NetworkId, Anchor> = Map::new("offered/");
pub(crate) const INTRODUCTION: Item<crate::Introduction> = Item::new("introduction");
pub(crate) const REACHING: Map<NetworkId, crate::Reaching> = Map::new("reaching/");
pub(crate) const READS: Item<u8> = Item::new("reads");
pub(crate) const PEER_READS: Map<LinkId, u8> = Map::new("peer-reads/");
pub(crate) const CARDS: Map<(LinkId, u64), crate::Cards> = Map::new("cards/");
pub(crate) const GIVEN: Map<(LinkId, abi::AccountNumber), u64> = Map::new("given/");
pub(crate) const GIVEN_TO: Set<(abi::AccountNumber, LinkId)> = Set::new("given-to/");
pub(crate) const PEOPLE: Map<(LinkId, u64), crate::People> = Map::new("people/");
pub(crate) const AWAITED: Map<(LinkId, abi::AccountNumber), Open<crate::Crossing>> =
    Map::new("awaited-pictures/");
pub(crate) const SPOKEN: Map<String, Vec<Version>> = Map::new("spoken/");
pub(crate) const EVERY_LINK: Map<String, crate::EveryLink> = Map::new("every-link/");
pub(crate) const SAID: Map<(LinkId, String), Vec<Version>> = Map::new("said/");
pub(crate) const HEARD: Map<(LinkId, String), Heard> = Map::new("heard/");
pub(crate) const HEARING: Set<(LinkId, String)> = Set::new("hearing/");
pub(crate) const UNSPOKEN: Set<(LinkId, String)> = Set::new("unspoken/");
pub(crate) const RECORDS: Map<Version, String> = Map::new("records/");
pub(crate) const RECORDING: Map<(LinkId, Version), String> = Map::new("recording/");
pub(crate) const UNRECORDED: Set<(LinkId, Version)> = Set::new("unrecorded/");
pub(crate) const OFFERS: Map<(LinkId, String, Vec<u8>), (BlobId, u64)> = Map::new("offers/");
pub(crate) const NEXT_CARRIAGE: Item<u64> = Item::new("next-carriage");
pub(crate) const CARRIAGES: Map<u64, Carriage> = Map::new("carriages/");
pub(crate) const TELLING: Map<(String, u64), u64> = Map::new("telling/");
pub(crate) const UNCLAIMED: Set<u64> = Set::new("unclaimed/");
pub(crate) const CLAIMS: Set<(Vec<u8>, u64)> = Set::new("claims/");
pub(crate) const STANDS: Item<u64> = Item::new("stands");
pub(crate) const SPOKE: Item<u64> = Item::new("spoke");
pub(crate) const STANDS_FROM: Map<LinkId, u64> = Map::new("stands-from/");
pub(crate) const RELAYED: Map<LinkId, u64> = Map::new("relayed/");
pub(crate) const STUCK: Map<(LinkId, u8), String> = Map::new("stuck/");
pub(crate) const UNWRITTEN: Map<(LinkId, Vec<u8>), String> = Map::new("unwritten/");
pub(crate) const AWAY: Set<(LinkId, Vec<u8>)> = Set::new("away/");
pub(crate) const SAID_AWAY: Map<LinkId, u64> = Map::new("said-away/");
pub(crate) const FORMATS: Map<LinkId, Version> = Map::new("formats-told/");
pub(crate) const ASKED: Set<(LinkId, u64)> = Set::new("asked/");
pub(crate) const ASKED_WHOLE: Item<()> = Item::new("asked-whole");
pub(crate) const CLOSED: Set<LinkId> = Set::new("closed/");
pub(crate) const UNTOLD: Set<LinkId> = Set::new("untold/");
pub(crate) const WATCHES: Map<(LinkId, String), Vec<u8>> = Map::new("watch/");
pub(crate) const PERIODS: Map<LinkId, u64> = Map::new("trust-period/");
pub(crate) const SINCE: Map<LinkId, u64> = Map::new("trusted-since/");
pub(crate) const WRITTEN_AT: Map<Vec<u8>, u64> = Map::new("written-at/");

pub(crate) fn written_now(ctx: &::program::ExecCtx, row: Vec<u8>) {
    WRITTEN_AT.put(ctx, &row, &ctx.env().height);
}
