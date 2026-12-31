//! A connection between two networks: whether a stranger may connect at all, which roles each network
//! lets the other use, and what the one that asks and the one that is asked tell and prove each other
//! until both have said yes.
use abi::NetworkId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::{Coordinators, Greeting, LinkId, Relay};

/// The most roles one network asks another for, and the longest it says why, in bytes.
pub const MOST_ASKED: usize = 8;
pub const LONGEST_WHY: usize = 500;

/// What answers a network's join in place of a link: the code of each refusal, which the relay that
/// joins goes on by. A relay that knows none of them shows its people the sentence beside it.
pub mod answers {
    /// Its people have to be asked, and have not been: send `AskToJoin`.
    pub const ASK: &str = "ask-to-join";
    /// They have been asked and have not answered.
    pub const WAITS: &str = "waits-for-an-answer";
    /// Nobody may ask.
    pub const SHUT: &str = "door-is-shut";
    /// They said no.
    pub const REFUSED: &str = "kept-out";

    /// [`WAITS`] and [`SHUT`] as the network that asked keeps and shows them.
    pub const IS_ASKED: &str = "its people have been asked, and have not answered yet";
    pub const IS_SHUT: &str = "its people let nobody ask: give them this network's address, and the two connect once they use it";
}

/// Whether a network this one has not named may connect with it. One it named may, whatever this says.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Position {
    Shut = 0,
    /// One that asks waits until somebody who holds this network's links answers.
    Ask = 1,
    /// Each is let in by itself, and may use `roles` here.
    Open {
        roles: Vec<String>,
        greeting: Option<Greeting>,
    } = 2,
}

abi::words! {
    /// What a network said to another about one role.
    pub enum Answer {
        /// Yes, to that network.
        Named = 0,
        /// Yes, as the door gives the role to whoever it lets in.
        Door = 1,
        /// No. The other network's people are not asked about again.
        Declined = 2,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Said {
    pub role: String,
    pub answer: Answer,
}

/// What one network lets another use, over whichever link: each role it has answered for, by name. It
/// is one row at the network that says it, and proven to the one it is about.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Allows {
    pub roles: Vec<Said>,
}

impl Allows {
    pub fn answer(&self, role: &str) -> Option<Answer> {
        let said = self.roles.iter().find(|said| said.role == role);
        said.map(|said| said.answer)
    }

    pub fn lets(&self, role: &str) -> bool {
        matches!(self.answer(role), Some(Answer::Named | Answer::Door))
    }

    pub fn say(&mut self, role: &str, answer: Answer) {
        match self.roles.iter_mut().find(|said| said.role == role) {
            Some(said) => said.answer = answer,
            None => self.roles.push(Said {
                role: role.to_owned(),
                answer,
            }),
        }
        self.roles.sort_by(|one, other| one.role.cmp(&other.role));
    }

    pub fn said(&self, answer: Answer) -> impl Iterator<Item = &str> {
        let of_it = self.roles.iter().filter(move |said| said.answer == answer);
        of_it.map(|said| said.role.as_str())
    }

    /// Every role it says yes to.
    pub fn open(&self) -> impl Iterator<Item = &str> {
        let open = |said: &&Said| matches!(said.answer, Answer::Named | Answer::Door);
        self.roles
            .iter()
            .filter(open)
            .map(|said| said.role.as_str())
    }

    pub fn names_any(&self) -> bool {
        self.said(Answer::Named).next().is_some()
    }
}

/// What a network asks another for as it connects, in its own words: a row it proves, so nobody asks
/// in its name.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Asks {
    pub roles: Vec<String>,
    pub why: String,
}

pub fn allows_key(network: &NetworkId) -> Vec<u8> {
    [b"allows/".as_slice(), network].concat()
}

pub fn asks_key(network: &NetworkId) -> Vec<u8> {
    [b"asks/".as_slice(), network].concat()
}

pub fn refused_key(network: &NetworkId) -> Vec<u8> {
    [b"refused/".as_slice(), network].concat()
}

/// A network this one connects with by its address, until the link is confirmed or given up.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Connecting {
    /// The name the address gives it, then the one its own proof does.
    pub name: String,
    pub relays: Vec<Relay>,
    pub meeting: Coordinators,
    /// What the validators go by whom the address was made under (`light::SetDigest`).
    pub set: [u8; 16],
    /// The newest try, which each `ConnectWith` and each `LookAgain` takes anew.
    pub attempt: u64,
    /// The height the newest try began at.
    pub since: u64,
    pub stage: Stage,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Stage {
    /// A computer of this network looks for one of that network.
    Finding = 0,
    /// None was reached, or what it said proves nothing.
    Unreached { why: String } = 1,
    /// Reached and proven. The link stands here and waits until that network links back.
    Asking { link: LinkId } = 2,
    /// That network's people said no.
    Declined = 3,
}

/// How a request that waits here stands.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Asked {
    /// Its number, which `Accept` and `Decline` name so that an older answer decides nothing.
    pub asked: u64,
    pub roles: Vec<String>,
    /// In that network's own words, where it asks to connect.
    pub why: Option<String>,
    /// When it came.
    pub since: u64,
    /// The request in approvals that puts it before whoever holds links; none while it waits behind
    /// another network's, or where nobody could be asked.
    pub approval: Option<u64>,
}

/// Everything between this network and one other, by that network's id.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Connection {
    pub network: NetworkId,
    /// What it calls itself.
    pub name: String,
    /// What it goes by here.
    pub called: Option<String>,
    /// The newest link that is confirmed and open.
    pub link: Option<LinkId>,
    /// What it may use here.
    pub ours: Allows,
    /// What this network may use there, as it last proved it; none until it has.
    pub theirs: Option<Allows>,
    pub asks: Option<Asked>,
    pub connecting: Option<Connecting>,
    /// Why it is not reached, where a link stands that does not get through, or why its people have not been
    /// asked, while `connecting` is `Asking`.
    pub stuck: Option<String>,
}

/// A role a linked network can use here. The words are those of [`crate::lets::IN_WORDS`]; a protocol
/// role with none there goes by its own name.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Usable {
    pub role: String,
    pub title: String,
    pub says: String,
    /// That network needs no yes of its own for it to work.
    pub one_sided: bool,
    /// Its program takes it from every linked network.
    pub from_all: bool,
}
