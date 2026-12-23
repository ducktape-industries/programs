//! What stands for an account at a glance, for a phone's home screen: panels of a few rows, each made
//! by the program whose they are when it is asked, which answers the role alone (`for_the_seat`). Its
//! `RegisterPanels` names the tags of its query and reply.
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::AccountNumber;

/// The tag of the query that takes one `PanelsFor`, and of the reply that answers `Vec<Open<Panel>>`.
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

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Panel {
    pub name: String,
    pub title: String,
    pub room: PanelRoom,
    pub count: Option<String>,
    pub rows: Vec<Open<PanelRow>>,
    pub link: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PanelRow {
    pub who: Option<AccountNumber>,
    pub text: String,
    pub mark: PanelMark,
    pub link: Option<String>,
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
