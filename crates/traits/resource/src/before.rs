//! What a program answered of its things before the trait, under queries of its own that whoever kept
//! the conversations was told of. A live shape only grows, so those queries still answer in it, for
//! programs built before the trait to ask; a program that shares a conversation's keeping with
//! whoever keeps it says so here too.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};

use crate::{Posting, Readers};

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
pub struct Access {
    pub readers: Readers,
    pub group: Option<Vec<u8>>,
    pub posting: Posting,
    pub hears_posts: bool,
    pub moving: bool,
}

impl Access {
    pub const OPEN: Access = Access {
        readers: Readers::Anyone,
        group: None,
        posting: Posting::Anyone,
        hears_posts: false,
        moving: false,
    };
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
pub struct Linked {
    pub kind: String,
    pub id: String,
    pub seq: Option<u64>,
}

impl From<crate::Access> for Access {
    fn from(said: crate::Access) -> Access {
        Access {
            readers: said.readers,
            posting: said.posting,
            ..Access::OPEN
        }
    }
}
