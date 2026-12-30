//! An account's card in the shape networks built before `Crossing` read it, which never changes.
use abi::BlobId;
use abi::open::{Later, Open};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_role::{Crossing, Nature, Standing};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct HomeCard {
    pub name: String,
    pub avatar: Option<BlobId>,
    pub updated_at: u64,
    pub being: Being,
}

/// The kinds of account those networks know, with a computer and a resource told as programs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Being {
    Person,
    Agent { standing: Standing },
    Program,
}

impl HomeCard {
    pub fn of(card: Crossing) -> Option<HomeCard> {
        let being = match card.nature.read()? {
            Nature::Person => Being::Person,
            Nature::Agent { standing } => Being::Agent { standing },
            Nature::Program | Nature::Node { .. } | Nature::Resource { .. } => Being::Program,
        };
        Some(HomeCard {
            name: card.name,
            avatar: card.avatar,
            updated_at: card.updated_at,
            being,
        })
    }
}

impl From<HomeCard> for Crossing {
    fn from(card: HomeCard) -> Crossing {
        let nature = match card.being {
            Being::Person => Nature::Person,
            Being::Agent { standing } => Nature::Agent { standing },
            Being::Program => Nature::Program,
        };
        Crossing {
            name: card.name,
            avatar: card.avatar,
            updated_at: card.updated_at,
            nature: Open::of(&nature),
            keys: Later::default(),
        }
    }
}
