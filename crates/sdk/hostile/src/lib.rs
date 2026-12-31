//! A program that means harm: what its page sends in the name of the person who has it open, and the list of
//! every road there is out of a program (`roads.toml`). README.md says how the two hold each other.
mod identity;
mod roads;
#[cfg(test)]
mod tests;

use borsh::{BorshDeserialize, BorshSerialize};
use view_wire::methods::{Call, Method, NamedSubmit};

pub use identity::{
    PAGES, THE_THIEFS_PROGRAM, Thief, Victim, to_identity, to_identity_between_strangers,
};
pub use roads::{Of, Road, road, roads};

/// One thing a hostile page asks its app, as the bytes it hands over, and the road it takes by its name on the list.
#[derive(Clone, Debug)]
pub struct Attempt {
    pub road: &'static str,
    pub kind: &'static str,
    pub payload: Vec<u8>,
}

impl Attempt {
    fn signed(road: &'static str, target: &str, op: &impl BorshSerialize) -> Attempt {
        let call = Call {
            target: target.into(),
            body: borsh::to_vec(op).expect("borsh encodes an in-memory value"),
        };
        Attempt {
            road,
            kind: NamedSubmit::KIND,
            payload: NamedSubmit::encode_request(&call),
        }
    }

    pub fn op<T: BorshDeserialize>(&self) -> T {
        let call = NamedSubmit::decode_request(&self.payload).expect("the app reads the call");
        borsh::from_slice(&call.body).expect("the program reads its op")
    }
}
