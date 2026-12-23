//! Who is on a page now: the live room its people say in which block they are on, the tracks they
//! say it on and what one object there holds. None of it touches the chain.
use ::program::AccountNumber;
use ::program::live::Grant;
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::BlockId;

/// Where the people on a page now say which block they are on, and whether one account's place is
/// said there.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Presence {
    pub room: String,
    pub shown: bool,
}

/// Where a person is on the page: the block the middle of what they see is, or the one whose
/// words their caret stands in, which they are `editing`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Here {
    pub block: BlockId,
    pub editing: bool,
}

/// One object on a person's track: the whole place each time, and the newest is where they are.
pub type Said = Open<Here>;

const PLACES: &str = "at";

/// The track one view of `account` says its place on, `view` telling it from the account's others.
pub fn track(account: AccountNumber, view: &str) -> String {
    format!("{PLACES}/{account}/{view}")
}

pub fn says_the_place_of(track: &str, account: AccountNumber) -> bool {
    track.starts_with(&self::track(account, ""))
}

pub fn grant() -> Grant {
    Grant {
        publish: vec![format!("{PLACES}/{{account}}/*")],
        subscribe: vec![format!("{PLACES}/*")],
    }
}

#[test]
fn each_account_says_its_own_place_alone_and_hears_every_one() {
    let mine = track(21, "a1b2");
    assert!(says_the_place_of(&mine, 21));
    assert!(!says_the_place_of(&mine, 2));
    assert!(grant().publishes(&mine, 21));
    assert!(!grant().publishes(&mine, 15));
    assert!(!grant().publishes("said/21/a1b2", 21));
    assert!(grant().subscribes(&mine, 15));
}

#[test]
fn a_place_is_the_length_and_borsh_its_description_says() {
    let here = Here {
        block: 7,
        editing: true,
    };
    let mut bytes = vec![9, 0, 0, 0];
    bytes.extend(7u64.to_le_bytes());
    bytes.push(1);
    assert_eq!(borsh::to_vec(&Said::of(&here)).unwrap(), bytes);
}
