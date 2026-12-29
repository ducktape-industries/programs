//! How a program built before the `notifier` trait says where it answers a notice's words and its
//! panels, and a notice finished with them.
use abi::open::{Later, Open};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Cause, Error, ProgramId};

use crate::{Actor, Change, Kind, Notice, Object, Reason, Reported, Said, Source, Words};

/// The tag of the query that takes one `Reported`, and of the reply that answers `Option<Words>`, or
/// `Option<Open<Drawn>>` where the program reports with `ReportDrawn`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct WordsAsk {
    pub query: u8,
    pub reply: u8,
}

/// The tag of the query that takes one `PanelsFor`, and of the reply that answers it: `Vec<Open<Panel>>` for
/// `RegisterPanels`, `Vec<Open<PanelRow>>` for `RegisterAsks`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PanelsAsk {
    pub query: u8,
    pub reply: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Worded {
    pub notice: Notice,
    pub stands: bool,
    /// For what took a notice back, the number of the notice it ends.
    pub ends: Option<u64>,
    /// None where the program that reported it has nothing left to say of it.
    pub words: Option<Words>,
}

/// `Worded` for a reader no Set of this network brings along, such as a phone's app: what it does
/// not know costs it that part alone.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Told {
    pub notice: Open<Notice>,
    pub stands: bool,
    pub ends: Option<u64>,
    pub words: Option<Open<Words>>,
    pub said: Later<Option<(ProgramId, Open<Said>)>>,
    /// As `Drawn` gives it.
    pub thread: Later<Option<u64>>,
    /// When its change was recorded, in Unix milliseconds; none of one from before the role kept that.
    pub at: Later<Option<u64>>,
}

/// A page of what an account was told, each notice finished and the quiet ones left out.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ToldPage {
    pub height: u64,
    pub items: Vec<Open<Told>>,
    /// The last of the account's notices this page went through, quiet ones among them: what its
    /// reader goes on after.
    pub through: u64,
    /// Whether the account has notices past `through`.
    pub more: bool,
}

impl From<Worded> for Told {
    fn from(worded: Worded) -> Told {
        Told {
            notice: Open::from(worded.notice),
            stands: worded.stands,
            ends: worded.ends,
            words: worded.words.map(Open::from),
            said: Later(None),
            thread: Later(None),
            at: Later(None),
        }
    }
}

impl WordsAsk {
    pub fn of<Q: BorshSerialize>(
        query: impl FnOnce(Box<Reported>) -> Q,
        reply: &impl BorshSerialize,
    ) -> Result<WordsAsk, Error> {
        let tag = |value: Vec<u8>| value.first().copied().unwrap_or_default();
        let any = Box::new(Reported(Change {
            seq: 0,
            source: Source {
                program: ProgramId::default(),
                object: Object::new("any", "any")?,
            },
            revision: 0,
            recipient: 0,
            reason: Reason::Mention,
            kind: Kind::Added,
            detail: Vec::new(),
            actor: Actor::System,
            cause: Cause::Direct,
            height: 0,
        }));
        Ok(WordsAsk {
            query: tag(abi::encode(&query(any))),
            reply: tag(abi::encode(reply)),
        })
    }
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
