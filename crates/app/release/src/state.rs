//! Everything release keeps: what this network published, for whom, and what it follows; each arrived
//! release, the ones told go or waiting to land, the calls that wait for what comes of a go, and what
//! waits for whom; what came for an app that does not run here; and what its senders said of the code
//! each replaces; and what the codes it judges say of themselves and of each other.
use std::collections::{BTreeMap, BTreeSet};

use ::program::schema::judge::Unmet;
use awaits_contract::Several;
use store::{Item, Map, Set};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::{
    AccountNumber, Answered, Arrival, BlobId, Checksum, Coming, Follow, LinkId, NetworkId, Note,
    Origin, ProgramId, Published, Released, Wanted,
};

/// A place in what a channel carries, in the order it is told: release `.0` has `(.0, 0)`, and the
/// `.1`-th word said of all up to that release (`Bundle`) comes after it.
pub type Place = (u64, u64);

/// How far a follower was told what a channel carries, and the last place of the page it has not
/// answered yet, while there is one: it is told nothing more until it does.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Told {
    pub up_to: Place,
    pub awaits: Option<Place>,
}

/// A release as its channel told it, with the checksum it came with.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sent {
    pub released: Released,
    pub checksum: Option<Checksum>,
}

/// What a publisher said of all a channel carried up to its n-th release.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Said {
    pub n: u64,
    pub note: String,
}

/// Where something lies in a code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Lies {
    pub offset: u64,
    pub len: u64,
}

/// What a code says of itself: the short sections a judging asks for as they stand in it, where the long
/// ones lie, and whom it calls, or why that can't be told.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Says {
    pub short: BTreeMap<String, Vec<u8>>,
    pub long: BTreeMap<String, Lies>,
    pub calls: Result<Vec<Called>, String>,
}

/// One whom a code calls or its view asks, by the role or the program it names, and the interface of that
/// one it was built against: its SHA-256, and where it lies in the code.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Called {
    pub name: String,
    pub is_a_role: bool,
    pub by_its_view: bool,
    pub built_against: [u8; 32],
    pub lies: Lies,
}

/// A `judge::Reason` as it is kept: what it says, and what the code shows of it.
pub type Shown = (String, Option<String>);

pub const NEXT_IN: Map<String, u64> = Map::new("next/");
pub const PUBLISHED: Map<(String, u64), Published> = Map::new("published/");
pub const NEWEST: Map<(String, String), u64> = Map::new("newest/");
pub const SUBSCRIBERS: Set<(String, LinkId)> = Set::new("subscribers/");
pub const ANSWERS: Map<(String, LinkId, String), Answered> = Map::new("answers/");
pub const BUNDLES: Map<String, Said> = Map::new("bundles/");
pub const CARRIES: Set<(String, Place)> = Set::new("carries/");
pub const TOLD_TO: Map<(String, LinkId), Told> = Map::new("told_to/");
pub const IDLE_FOLLOWERS: Set<(String, Place, LinkId)> = Set::new("idle/");

pub const FOLLOWS: Map<(LinkId, String), Follow> = Map::new("follows/");
pub const SOURCES: Map<String, (LinkId, String)> = Map::new("sources/");
pub const HEARD: Map<String, u64> = Map::new("heard/");
pub const NEXT_ARRIVAL: Item<u64> = Item::new("next_arrival");
pub const ARRIVALS: Map<u64, Arrival> = Map::new("arrivals/");
pub const LATEST: Map<String, u64> = Map::new("latest/");
pub const TOLD_GO: Set<u64> = Set::new("told_go/");
pub const GOING: Several = Several::new("going/", "going_with/");
pub const AUTO: Set<(LinkId, String)> = Set::new("auto/");
/// The newest release of each program that does not run here, as each followed channel told it.
pub const TURNED_DOWN: Map<(LinkId, String, String), Sent> = Map::new("turned_down/");
/// The program whose update each arrival of one that never ran here comes along with, until it runs.
pub const COMES_WITH: Map<u64, ProgramId> = Map::new("comes_with/");
pub const COMING: Map<(LinkId, String), Coming> = Map::new("coming/");
pub const SAID_OF: Map<u64, String> = Map::new("said_of/");
/// The code whose place each arrival was to take in the vote it was last asked for in, none where it
/// took nobody's.
pub const ASKED_OVER: Map<u64, Option<BlobId>> = Map::new("asked_over/");
/// Each arrival that waits for a program to move, or for one to fill the role named in its place.
pub const HELD_FOR: Set<(ProgramId, u64)> = Set::new("held_for/");
/// The last arrival that needed the newer rules release had valset ask for last.
pub const ASKED_TO_BEGIN_FOR: Item<u64> = Item::new("asked_to_begin_for");
pub const LANDS: Map<(u64, ProgramId), Brought> = Map::new("lands/");
pub const ASKING: Set<u64> = Set::new("asking/");
pub const ORIGINS: Map<(LinkId, Vec<u8>), Origin> = Map::new("origins/");
pub const HEARS: Item<[ProgramId; 3]> = Item::new("hears");
pub const WANTED: Map<(NetworkId, String), Wanted> = Map::new("wanted/");
pub const WANTED_AUTO: Set<(NetworkId, String)> = Set::new("wanted_auto/");

pub const NOTES: Map<Vec<u8>, Note> = Map::new("notes/");
pub const ISSUED: Map<(Vec<u8>, String), u64> = Map::new("issued/");
pub const ISSUED_CHECKSUMS: Map<(String, u64), Checksum> = Map::new("issued_checksums/");
pub const CHECKSUMS: Map<Vec<u8>, Checksum> = Map::new("checksums/");
pub const PENDING: Map<u64, Pending> = Map::new("pending/");

/// What each code that runs or waits says of itself, by its id, as far as a judging asked.
pub const SAYS: Map<Vec<u8>, Says> = Map::new("says/");
/// Why the first code may not take the place of the second, none where it may.
pub const BREAKS: Map<(Vec<u8>, Vec<u8>), Option<Shown>> = Map::new("breaks/");
/// How the first code, run under that name, meets who was built against the interface of that SHA-256:
/// none where it reads and answers all they send.
pub const MEETS: Map<(Vec<u8>, ProgramId, [u8; 32]), Option<Unmet>> = Map::new("meets/");

/// The arrival a waiting change brings, and who scheduled that change (null for the vote).
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Brought {
    pub arrival: u64,
    pub by: Option<AccountNumber>,
}

pub const SENT_TO: Map<(String, u64), Option<LinkId>> = Map::new("sent/");
pub const BUNDLED_TO: Map<String, Option<LinkId>> = Map::new("bundled_to/");
pub const CAUGHT_UP_TO: Map<(String, LinkId), Option<String>> = Map::new("caught/");

/// The table earlier builds counted a followed channel's waiting arrivals in, for one notice of them.
pub const WAITED: &str = "waiting/";

/// A row of `WAITED`: the arrivals, and the revision of their notice.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Waiting {
    pub arrivals: BTreeSet<u64>,
    pub revision: u64,
}

/// What a message release sent with a wanted reply was for.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Pending {
    /// crosspond's Request for one blob of an arrived release.
    Request { arrival: u64, blob: BlobId },
    /// programs' scheduling of an arrived release's Set.
    Set { arrival: u64 },
    /// The scheduler's booking of the run that judges an arrived release.
    Judge { arrival: u64 },
    /// What earlier builds kept in place of `AskFor`, not saying for which arrivals.
    Ask { link: LinkId, channel: String },
    /// valset's asking the validators for one vote for these arrivals of a followed channel.
    AskFor {
        link: LinkId,
        channel: String,
        holds: BTreeSet<u64>,
    },
}
