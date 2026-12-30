//! What identity answers by the `ahead` trait: which of its ops wait for the person's own signature.
use ::program::AccountNumber;
use ahead_trait::Ahead;

use crate::Op;
use crate::agreed::is_signed_alone;
use crate::program::Identity;

impl Ahead for Identity {
    fn in_person(account: AccountNumber, op: &Op) -> bool {
        is_signed_alone(account, op)
    }
}
