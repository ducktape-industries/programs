//! Whether the network answers its own accounts and computers alone, as the validators role says it.
use borsh::{BorshDeserialize, BorshSerialize};

use abi::kernel::validators::{Member, QueryPolicy};

use crate::{Error, QueryCtx, code};

/// What the SDK asks the validators role, byte for byte that role's own query.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Read {
    /// The network's computers.
    Members = 1,
    /// Whom the network answers.
    QueryPolicy = 6,
}

/// The role's answer, byte for byte its own reply.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    /// Every member, validator or resident.
    Members(Vec<Member>) = 1,
    /// The policy in force.
    QueryPolicy(QueryPolicy) = 6,
}

impl QueryCtx {
    pub fn answers_its_own_alone(&self) -> Result<bool, Error> {
        let role = self.env().role(abi::role::VALIDATORS)?.clone();
        match self.query(role, &Read::QueryPolicy)? {
            Reply::QueryPolicy(policy) => Ok(policy == QueryPolicy::Closed),
            Reply::Members(_) => Err(Error::new(
                code::UNEXPECTED_REPLY,
                "the validators role answered QueryPolicy with its members",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Env, MockHost};

    fn says(answer: Reply) -> MockHost {
        let host = MockHost::default();
        let role = MockHost::role(abi::role::VALIDATORS);
        let answers = move |_: Env, _: &[u8]| Ok(abi::encode(&answer));
        host.borrow_mut().siblings.insert(role, Box::new(answers));
        host
    }

    #[test]
    fn a_network_answers_its_own_alone_where_the_validators_role_says_so() {
        let closed = |host: &MockHost| host.query(MockHost::env("poll")).answers_its_own_alone();
        assert_eq!(closed(&MockHost::default()), Ok(false));
        assert_eq!(
            closed(&says(Reply::QueryPolicy(QueryPolicy::Signed))),
            Ok(false)
        );
        assert_eq!(
            closed(&says(Reply::QueryPolicy(QueryPolicy::Open))),
            Ok(false)
        );
        assert_eq!(
            closed(&says(Reply::QueryPolicy(QueryPolicy::Closed))),
            Ok(true)
        );
        let unasked = closed(&says(Reply::Members(Vec::new())));
        assert_eq!(unasked.unwrap_err().code, code::UNEXPECTED_REPLY);
    }
}
