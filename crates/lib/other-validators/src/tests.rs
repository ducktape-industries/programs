//! The validators role's suite on this second program, beside the awaits it says its ends to.
use program::{MockChain, MockHost};

use super::*;

struct Fixture;

impl conformance::validators::Fixture for Fixture {
    type Program = Council;

    fn chain(&self) -> MockChain {
        let mut chain = MockChain::founded(MockHost::roles());
        chain.seat::<Council>(MockHost::role(abi::role::VALIDATORS));
        chain.seat::<awaits::Awaits>(MockHost::role(abi::role::AWAITS));
        identity_role::mock::answer_identity(&chain);
        chain
    }
}

#[test]
fn fills_the_validators_role() {
    conformance::validators::run(&Fixture);
}

#[test]
fn answers_what_the_validators_role_is_asked() {
    conformance::answers::<validators_role::Contract, Council>();
}
