//! Which cell each person is writing in now: the live room the people of a table say it in, the tracks
//! they say it on and what one object there holds. None of it touches the chain.
use abi::AccountNumber;
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::live::Grant;

/// The cell a person is writing in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Here {
    pub row: u64,
    pub column: u32,
}

/// One object on a person's track: the newest is where they are, and the track ends as they leave.
pub type Said = Open<Here>;

const CELLS: &str = "at";

pub fn room(table: u64) -> String {
    format!("table/{table}")
}

/// The track one view of `account` says its cell on, `view` telling it from the account's others.
pub fn track(account: AccountNumber, view: &str) -> String {
    format!("{CELLS}/{account}/{view}")
}

/// Each says their own and hears everybody's.
pub fn grant() -> Grant {
    Grant {
        publish: vec![format!("{CELLS}/{{account}}/*")],
        subscribe: vec![format!("{CELLS}/*")],
    }
}

#[test]
fn each_account_says_its_own_cell_alone_and_hears_every_one() {
    let mine = track(21, "a1b2");
    assert!(grant().publishes(&mine, 21));
    assert!(!grant().publishes(&mine, 15));
    assert!(grant().subscribes(&mine, 15));
}

#[test]
fn a_cell_is_the_length_and_borsh_the_ops_description_says() {
    let here = Here { row: 7, column: 2 };
    let mut bytes = vec![12, 0, 0, 0];
    bytes.extend(7u64.to_le_bytes());
    bytes.extend(2u32.to_le_bytes());
    assert_eq!(borsh::to_vec(&Said::of(&here)).unwrap(), bytes);
}
