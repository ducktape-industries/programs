//! Whether the network answers its own accounts and computers alone, as the validators role says it.
use borsh::{BorshDeserialize, BorshSerialize};

use abi::kernel::validators::QueryPolicy;
use abi::open::Open;

use crate::{Error, QueryCtx, unexpected_reply};

/// What the SDK asks the validators role, byte for byte that role's own query.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Read {
    /// What the network runs by, as of a block or now.
    Settings { at_height: Option<u64> } = 39,
}

/// The role's answer, byte for byte its own reply.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Settings(Open<Settings>) = 38,
}

/// What the role says first of all the network runs by: whom it answers.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Settings {
    pub queries: QueryPolicy,
}

impl QueryCtx {
    pub fn answers_its_own_alone(&self) -> Result<bool, Error> {
        let role = self.env().role(abi::role::VALIDATORS)?.clone();
        let reply = self.query(&role, &Read::Settings { at_height: None })?;
        let Reply::Settings(settings) = &reply;
        let settings = settings.read();
        let settings = settings.ok_or_else(|| unexpected_reply(&role, "Settings", &reply))?;
        Ok(settings.queries == QueryPolicy::Closed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Env, MockHost, code};

    fn says(settings: Vec<u8>) -> MockHost {
        let host = MockHost::default();
        let role = MockHost::role(abi::role::VALIDATORS);
        let answer = Reply::Settings(Open::carried(settings));
        let answers = move |_: Env, _: &[u8]| Ok(abi::encode(&answer));
        host.borrow_mut().siblings.insert(role, Box::new(answers));
        host
    }

    #[test]
    fn a_network_answers_its_own_alone_where_the_validators_role_says_so() {
        let closed = |host: &MockHost| host.query(MockHost::env("poll")).answers_its_own_alone();
        assert_eq!(closed(&MockHost::default()), Ok(false));
        for (queries, answers_its_own_alone) in [
            (QueryPolicy::Signed, false),
            (QueryPolicy::Open, false),
            (QueryPolicy::Closed, true),
        ] {
            let what_else_it_says = 7_u64;
            let settings = abi::encode(&(queries, what_else_it_says));
            assert_eq!(closed(&says(settings)), Ok(answers_its_own_alone));
        }
        let unread = closed(&says(Vec::new()));
        assert_eq!(unread.unwrap_err().code, code::UNEXPECTED_REPLY);
    }
}
