//! What an op of identity's own does that whoever carries it has to know (the trait `deeds`): those that
//! set something of their sender and of nobody else, as an agent asked to block somebody for a person
//! blocks them for itself.
use ::program::{Error, QueryCtx};
use deeds_trait::{Deed, Deeds};

use crate::Op;
use crate::program::Identity;

impl Deeds for Identity {
    fn deeds(_: &QueryCtx, op: Vec<u8>) -> Result<Vec<Deed>, Error> {
        let what = match abi::decode(&op) {
            Ok(Op::Block { .. }) => "whom an account blocks",
            Ok(Op::Entrust { .. } | Op::TakeBack { .. }) => "what others may do as an account",
            Ok(Op::AgreeAhead { .. } | Op::AgreeAheadTo { .. } | Op::AskMeAgain) => {
                "whose requests an account approves without being asked"
            }
            _ => return Ok(Vec::new()),
        };
        let what = what.to_owned();
        Ok(vec![Deed::Sets { what }])
    }
}
