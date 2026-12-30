//! What an op of ownership's own does that whoever carries it has to know (the trait `deeds`): the one
//! that sets what its sender's own new things start on, and nobody else's.
use ::program::{Error, QueryCtx};
use deeds_trait::{Deed, Deeds};

use crate::Op;
use crate::program::Ownership;

impl Deeds for Ownership {
    fn deeds(_: &QueryCtx, op: Vec<u8>) -> Result<Vec<Deed>, Error> {
        let sets_its_senders = matches!(abi::decode(&op), Ok(Op::SetDefault { .. }));
        let what = "the policy an account's new things start on".to_owned();
        Ok(sets_its_senders
            .then_some(Deed::Sets { what })
            .into_iter()
            .collect())
    }
}
