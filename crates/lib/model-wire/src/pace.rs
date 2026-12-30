//! How long an answer took where it was received, by the clock of the computer that received it: beside
//! the answer, so that who asked can part what the provider took from what the network did.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};

/// The header of an answer that holds a [`Pace`] as JSON.
pub const HEADER: &str = "x-harness-pace";

/// From the request sent on, how long until the answer began and until the last of it came, and which halo
/// received it, by its key in hex. An answer begins with its first event but an empty piece of text: a block
/// that opens counts, though a model may think long before the first word in it.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
pub struct Pace {
    pub first_us: u64,
    pub whole_us: u64,
    pub on: String,
}

impl Pace {
    /// None where the answer names none: who received it can't tell.
    pub fn of(headers: &[(String, String)]) -> Option<Pace> {
        let named = |(name, _): &&(String, String)| name.eq_ignore_ascii_case(HEADER);
        let (_, value) = headers.iter().find(named)?;
        serde_json::from_str(value).ok()
    }

    pub fn header(&self) -> (String, String) {
        let value = serde_json::to_string(self).expect("a pace is JSON");
        (HEADER.to_owned(), value)
    }
}
