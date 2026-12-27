//! A feed: one address outside this network followed from here, how it is read, and how it stands.
use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::recipe::{Holes, Part, Recipe};
use crate::thing::Thing;
use crate::when::When;

pub type FeedId = u64;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Feed {
    pub id: FeedId,
    pub name: String,
    pub by: AccountNumber,
    pub source: Source,
    pub state: State,
    /// How many things it has, and the step its newest move was.
    pub things: u64,
    pub steps: u64,
}

/// Where a feed's things come from.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Source {
    /// One of the network's computers reads an address.
    Read(Box<Address>) = 0,
    /// The account that opened it brings them itself.
    Brought = 1,
}

/// An address read every `every` minutes. `by` asked last to have it read as it stands, and
/// `taught_by` taught the recipe it is read by, none for one every network has: a computer reads it
/// for both. The recipe is the feed's own copy, as it was confirmed on real things. `always` are the
/// parts every one of those things had, so a part that is on none any more was taken away. `newest`
/// and `tag` are the service's own words for how far the last whole look came.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Address {
    pub address: String,
    pub by: AccountNumber,
    pub recipe: Option<Recipe>,
    pub taught_by: Option<AccountNumber>,
    pub holes: Holes,
    pub every: u32,
    pub confirmed: Option<Confirmed>,
    pub always: Vec<Part>,
    pub newest: Option<String>,
    pub tag: Option<String>,
    /// When it was last read whole and when it is read next, in ms.
    pub read: Option<u64>,
    pub next: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Confirmed {
    pub by: AccountNumber,
    pub time: u64,
}

/// How a feed stands. Times are in ms.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum State {
    /// Read for the first time, or again for another address or recipe.
    Reading = 0,
    /// Its sample waits for someone to say that each part is right.
    Asked = 1,
    /// It was never read, so there is nothing to confirm.
    Unread(Why) = 2,
    /// `trouble` kept the last look from being whole. Nobody is told of one.
    Following { trouble: Option<Why> } = 3,
    /// Two looks in a row were not whole, and it is read on at its times: this may pass by itself.
    Failing(Kept) = 4,
    /// It is read no more until someone acts.
    Stopped(Kept) = 5,
}

/// What keeps a feed from being read, and since when.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Kept {
    pub since: u64,
    pub why: Why,
}

/// Why an address was not read.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Why {
    /// Its server says there is nothing there.
    Gone { host: String, status: u16 } = 0,
    /// Its server opens it only to who signs in.
    SignIn { host: String, status: u16 } = 1,
    /// None of its things has a part any more that every one had.
    PartGone { host: String, part: Part } = 2,
    /// What came is not in the form its recipe reads.
    Unreadable { host: String, said: String } = 3,
    /// Its server did not answer, or said that it is in trouble itself.
    NoAnswer { host: String, said: String } = 4,
    /// Its server asks not to be read before `until`.
    AskedToWait { host: String, until: u64 } = 5,
    /// The computer it was handed to at `since` has not said what it read.
    ComputerSilent { node: Vec<u8>, since: u64 } = 6,
    /// No computer runs this program for who asked to have it read.
    NoComputer = 7,
    /// Nobody has shown this network how to read it.
    Unknown { host: String } = 8,
    /// It reads, and lists nothing to confirm on.
    Empty { host: String } = 9,
    /// The computer broke off as it read, which says nothing of what the server sends.
    BrokeOff { node: Vec<u8>, said: String } = 10,
}

impl State {
    /// Whether its address is read at its times.
    pub fn is_read_on(&self) -> bool {
        matches!(self, State::Following { .. } | State::Failing(_))
    }
}

impl Why {
    /// Whether it may be over by itself, so the address is read on at its times.
    pub fn may_pass(&self) -> bool {
        match self {
            Why::NoAnswer { .. }
            | Why::AskedToWait { .. }
            | Why::ComputerSilent { .. }
            | Why::NoComputer
            | Why::BrokeOff { .. } => true,
            Why::Gone { .. }
            | Why::SignIn { .. }
            | Why::PartGone { .. }
            | Why::Unreadable { .. }
            | Why::Unknown { .. }
            | Why::Empty { .. } => false,
        }
    }

    pub fn said(&self) -> String {
        match self {
            Why::Gone { host, .. } => {
                format!("{host} says there is nothing at this address any more.")
            }
            Why::SignIn { host, .. } => format!(
                "{host} opens this only to people who sign in. Feeds reads what anyone can open."
            ),
            Why::PartGone { host, part } => format!(
                "{host} no longer sends {}. Nothing has been taken in since, so nothing here is wrong.",
                part.said()
            ),
            Why::Unreadable { host, said } => {
                format!("What {host} sends does not read: {said}.")
            }
            Why::NoAnswer { host, said } => format!("{host} does not answer: {said}."),
            Why::AskedToWait { host, .. } => format!("{host} asks not to be read again yet."),
            Why::ComputerSilent { .. } => {
                "The computer that reads this has not answered.".to_owned()
            }
            Why::NoComputer => "No computer of this network reads this yet.".to_owned(),
            Why::Unknown { host } => {
                format!("Nobody has shown this network how to read {host}.")
            }
            Why::Empty { host } => format!("{host} lists nothing here yet."),
            Why::BrokeOff { said, .. } => {
                format!("The computer that reads this broke off: {said}.")
            }
        }
    }
}

/// The things a feed's first look brought, for a person to say that each part is right: the server
/// that sent them, and how many came in all.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sample {
    pub host: String,
    pub things: Vec<Sampled>,
    pub came: u32,
}

/// One real thing as the recipe reads it, and every field its service gave with it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sampled {
    pub thing: Thing,
    pub fields: Vec<Field>,
}

/// `at` is the path a recipe names it by, and `when` the moment it says, where it says one.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Field {
    pub at: String,
    pub said: String,
    pub when: Option<When>,
}

/// One look at an address, handed to a node: its number, what it is for, and since when.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Look {
    pub n: u64,
    pub node: Vec<u8>,
    pub since: u64,
    pub is_for: LookFor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum LookFor {
    /// Things to confirm a recipe on.
    ASample = 0,
    /// All there is as it begins to be followed, which nobody is told of.
    ItsBeginning = 1,
    /// What moved since the last one.
    WhatMoved = 2,
}

/// What a node is handed to read: the look, and all it needs to know of the feed to make it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Handed {
    pub look: Look,
    pub address: String,
    pub recipe: Option<Recipe>,
    pub holes: Holes,
    pub always: Vec<Part>,
    pub newest: Option<String>,
    pub tag: Option<String>,
}

/// What a node's look came to.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Got {
    /// A sample, and the recipe it was read by, which the node knew the form's own by where no
    /// recipe took the address.
    Sample {
        recipe: Box<Recipe>,
        sample: Sample,
    } = 0,
    /// Things that are others than the feed's own, and the look's end with its last ones.
    Things {
        things: Vec<Thing>,
        end: Option<Reached>,
    } = 1,
    Failed(Why) = 2,
    /// It was one of several in a run that broke off, so it is handed out again.
    GivenBack = 3,
}

/// How far a whole look came, in the service's own words, and the parts every thing of it had.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Reached {
    pub newest: Option<String>,
    pub tag: Option<String>,
    pub always: Vec<Part>,
}

/// The server's name in an address, as a person knows it.
pub fn host_of(address: &str) -> String {
    let after_the_scheme = address.split_once("://").map_or(address, |(_, rest)| rest);
    let ends = after_the_scheme
        .find(['/', '?', '#'])
        .unwrap_or(after_the_scheme.len());
    let host = &after_the_scheme[..ends];
    host.strip_prefix("www.").unwrap_or(host).to_lowercase()
}

#[test]
fn a_host_is_named_as_people_know_it() {
    let host = host_of("https://www.meetup.com/hackland-makerspace/events/ical/");
    assert_eq!(host, "meetup.com");
    assert_eq!(host_of("example.org?x=1"), "example.org");
}
