//! Every table metrics keeps: the round, the figures made of answers with the question each is settled as,
//! the round it was asked for in and when it was read, the shelves values stand on and how those spread, what each teller said last,
//! what moved each day, and the dashboards.
use std::collections::BTreeMap;

use ::program::schema::Table;
use ::program::{BlobId, ProgramId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Item, Map, Set};

use crate::{
    AccountNumber, Changed, Charted, DashboardChange, Definition, FigureId, Maker, Moved, Trouble,
};

/// A reading's place in time: how many `EVERY` had passed since 1970.
pub type Slot = u32;

/// How many days had passed since 1970.
pub type Day = u32;

pub type ShelfId = u32;

/// A figure made of a program's answer.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Made {
    pub program: ProgramId,
    pub definition: Definition,
    pub maker: Maker,
    pub made: u64,
    pub changed: Option<Changed>,
    pub trouble: Option<Trouble>,
    pub is_whole: bool,
}

/// A figure's question by the code that answers it, as it stands for as long as that code runs: written as
/// it is sent, and what of the code's schema reads the answer its places are in.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Settled {
    pub code: BlobId,
    pub question: Vec<u8>,
    pub answer: Vec<u8>,
}

/// How a place's totals are kept: what stands and what is a mean count what they are of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Keeps {
    Standing = 0,
    Growing = 1,
    Mean = 2,
}

/// What stands at one place of a shelf since `from`: a row from before is not of it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Place {
    pub figure: String,
    pub thing: String,
    pub keeps: Keeps,
    pub from: Slot,
}

/// What whoever counts for a shelf said last: its own totals since `began`, packed as a shelf's are, and
/// in `gone` the places an answer that names each thing there is names no more, each since when.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Said {
    pub slot: Slot,
    pub by: Vec<u8>,
    pub began: u64,
    pub totals: Vec<u8>,
    pub gone: Vec<(u32, Slot)>,
}

/// A day being laid beside the days before, shelf after shelf: first how much there was of each figure
/// is added up, and once `is_weighed`, what moved is kept.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Comparing {
    pub day: Day,
    pub is_weighed: bool,
    pub last: ShelfId,
    pub wholes: BTreeMap<String, u128>,
}

/// A dashboard, with the number its newest chart got and how many changes there were. The one metrics brings
/// has no `title` until somebody names it, and is called what the code says.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Board {
    pub title: Option<String>,
    pub maker: Option<AccountNumber>,
    pub made: u64,
    pub charts: Vec<Charted>,
    pub last_chart: u32,
    pub changes: u32,
}

pub const ROUND: Item<Slot> = Item::new("round");
pub const LEADS: Item<(Vec<u8>, Slot)> = Item::new("leads");

pub const LAST_NUMBER: Item<u32> = Item::new("last-number");
pub const MADE: Map<FigureId, Made> = Map::new("made/");
pub const OF: Set<(ProgramId, FigureId)> = Set::new("of/");
pub const SETTLED: Map<FigureId, Settled> = Map::new("settled/");
pub const ASKED: Map<FigureId, Slot> = Map::new("asked/");
pub const LAST_ASKED: Item<FigureId> = Item::new("last-asked");
pub const LAST_READ: Map<FigureId, Slot> = Map::new("read/");

pub const LOOKED: Item<u64> = Item::new("looked");
pub const TO_LOOK_AT: Set<ProgramId> = Set::new("to-look-at/");

pub const LAST_SHELF: Item<ShelfId> = Item::new("last-shelf");
pub const SHELVES: Map<(String, String), ShelfId> = Map::new("shelf/");
pub const PLACES: Map<ShelfId, Vec<Place>> = Map::new("places/");
pub const ON: Set<(String, ShelfId)> = Set::new("on/");
pub const AT: Map<(ShelfId, Slot), Vec<u8>> = Map::new("at/");
pub const SAID: Map<(ShelfId, Vec<u8>), Said> = Map::new("said/");

pub const SPREADS: Map<(ShelfId, Slot), Vec<u8>> = Map::new("spread/");
pub const SAID_SPREADS: Map<(ShelfId, Vec<u8>), Vec<u8>> = Map::new("said-spread/");

pub const COMPARING: Item<Comparing> = Item::new("comparing");
pub const COMPARED: Item<Day> = Item::new("compared");
/// The last day that had no other to be laid beside.
pub const ALONE: Item<Day> = Item::new("alone");
pub const MOVES: Map<(Day, u64, ShelfId, u32), Moved> = Map::new("moved/");

pub const LAST_DASHBOARD: Item<u32> = Item::new("last-dashboard");
pub const DASHBOARDS: Map<u32, Board> = Map::new("dashboard/");
pub const CHANGES: Map<(u32, u32), DashboardChange> = Map::new("dashboard-change/");

pub const TABLES: &[Table] = &[
    ROUND.table(),
    LEADS.table(),
    LAST_NUMBER.table(),
    MADE.table(),
    OF.table(),
    SETTLED.table(),
    ASKED.table(),
    LAST_ASKED.table(),
    LAST_READ.table(),
    LOOKED.table(),
    TO_LOOK_AT.table(),
    LAST_SHELF.table(),
    SHELVES.table(),
    PLACES.table(),
    ON.table(),
    AT.table(),
    SAID.table(),
    SPREADS.table(),
    SAID_SPREADS.table(),
    COMPARING.table(),
    COMPARED.table(),
    MOVES.table(),
    LAST_DASHBOARD.table(),
    DASHBOARDS.table(),
    CHANGES.table(),
    ALONE.table(),
];
