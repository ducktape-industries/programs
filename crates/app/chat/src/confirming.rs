//! What a card says of an op of this program before it goes (the `confirming` trait). One op has words: what
//! crosspond has chat do first for a network that comes in, which whoever lets that network in approves
//! with it.
use ::program::{Error, QueryCtx};
use confirming_trait::{Confirming, Said, Sending, Words, in_each};
use messaging_trait::plain_text;

use crate::Op;
use crate::program::Chat;
use crate::sentences::PACK;

impl Confirming for Chat {
    fn words(_: &QueryCtx, sending: Sending) -> Result<Vec<Said>, Error> {
        Ok(match abi::decode::<Op>(&sending.op) {
            Ok(Op::Pond { greeting, .. }) => {
                let says = plain_text(&greeting);
                in_each(&PACK, || {
                    Words::of(say!(opens_a_shared_channel)).fact(say!(first_message), &says)
                })
            }
            _ => Vec::new(),
        })
    }
}
