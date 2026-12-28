//! What stands for an account at a glance, for a phone's home screen: panels of a few rows, each made
//! by the program whose they are when it is asked, which answers the role alone (`for_the_seat`). Its
//! `RegisterPanels` names the tags of its query and reply. What waits on the account alone is asked apart
//! (`RegisterAsks`), in the same rows, so a reader that follows it is told of nothing else.
use abi::open::{Later, Open};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::progress::ProgressAsk;

use crate::{AccountNumber, PanelDrawn, PanelPress, PanelTongue};

/// The tag of the query that takes one `PanelsFor`, and of the reply that answers it: `Vec<Open<Panel>>` for
/// `RegisterPanels`, `Vec<Open<PanelRow>>` for `RegisterAsks`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PanelsAsk {
    pub query: u8,
    pub reply: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PanelsFor {
    pub account: AccountNumber,
    pub rows: u8,
}

abi::words! {
    pub enum PanelRoom {
        /// A line of its own for each row, the one it is about beside it.
        Wide = 0,
        /// A short list under its count.
        Square = 1,
    }
}

abi::words! {
    pub enum PanelMark {
        /// Not begun, or at rest.
        Rests = 0,
        Works = 1,
        /// Held until someone or something else is done.
        Waits = 2,
        /// To be done by the one the panel is for.
        Due = 3,
        Done = 4,
    }
}

abi::words! {
    /// What a panel is for, so a device offers it by its use and says that in its reader's language.
    pub enum PanelAbout {
        /// What waits on the one the panel is for.
        Asks = 0,
        /// What others are at, a row for each of them before a second of any.
        Work = 1,
        /// How much is left of what runs out and fills up again.
        Levels = 2,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Panel {
    pub name: String,
    pub title: String,
    pub room: PanelRoom,
    pub count: Option<String>,
    pub rows: Vec<Open<PanelRow>>,
    pub link: Option<String>,
    /// The title in other languages.
    pub titles: Later<Vec<PanelTongue>>,
    pub about: Later<Option<PanelAbout>>,
    /// How this program is asked how far along what a row links is, for a device that follows one thing.
    pub progress: Later<Option<ProgressAsk>>,
    /// The panel's own look, one drawing at most for a size; its rows stand for it at every other.
    pub drawn: Later<Vec<Open<PanelDrawn>>>,
}

abi::words! {
    /// How what waits on an account is left once it is let go without an answer, which a device says in
    /// its reader's language.
    pub enum Unanswered {
        /// Off their list, with nothing said to it: whoever asked goes on without them.
        Cleared = 0,
        /// Refused: a no, which its asker is told.
        Declined = 1,
    }
}

/// The press that takes a row off its reader's list without the answer it asks for.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PanelClear {
    pub leaves_it: Unanswered,
    /// An op of the program whose row it is, sent as a press's is.
    pub op: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PanelRow {
    pub who: Option<AccountNumber>,
    pub text: String,
    pub mark: PanelMark,
    pub link: Option<String>,
    /// What is said of it now, blank where nothing is; of a level (`PanelAbout::Levels`), how much is left.
    pub line: Later<String>,
    /// The time (ms) it stands so since; of a level, when it is full again.
    pub at: Later<Option<u64>>,
    /// On the first row of `who`: how many more things of theirs stand as this one does. 0 on any other.
    pub more: Later<u32>,
    /// None for what nobody can take back or takes more than one press: that is done where it is opened.
    pub press: Later<Option<PanelPress>>,
    /// Of what waits on its reader's answer, and none where it goes only by being answered.
    pub clears: Later<Option<PanelClear>>,
}

impl PanelsAsk {
    pub fn of(query: &impl BorshSerialize, reply: &impl BorshSerialize) -> PanelsAsk {
        let tag = |value: Vec<u8>| value.first().copied().unwrap_or_default();
        PanelsAsk {
            query: tag(abi::encode(query)),
            reply: tag(abi::encode(reply)),
        }
    }
}
