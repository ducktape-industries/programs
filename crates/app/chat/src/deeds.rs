//! What an op of chat's own does that whoever carries it has to know (the trait `deeds`): the one that
//! seats its sender and nobody else.
use ::program::{Error, QueryCtx};
use deeds_trait::{Deed, Deeds};

use crate::Op;
use crate::program::Chat;

impl Deeds for Chat {
    fn deeds(_: &QueryCtx, op: Vec<u8>) -> Result<Vec<Deed>, Error> {
        let seats_its_sender = matches!(abi::decode(&op), Ok(Op::Join { .. }));
        let what = "an account's seat in a room".to_owned();
        Ok(seats_its_sender
            .then_some(Deed::Sets { what })
            .into_iter()
            .collect())
    }
}
