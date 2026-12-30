//! The halo role's suite on this second program.
use program::{MockChain, MockHost};

use super::*;

struct Founded;

impl conformance::halo::Fixture for Founded {
    type Program = Yard;

    fn chain(&self) -> MockChain {
        let mut chain = MockChain::default();
        chain.seat::<Yard>(MockHost::role(abi::role::HALO));
        chain.seat::<scheduler::Scheduler>(MockHost::role(abi::role::SCHEDULER));
        chain
    }
}

#[test]
fn fills_the_halo_role() {
    conformance::halo::run(&Founded);
}

#[test]
fn answers_what_the_halo_role_is_asked() {
    conformance::answers::<halo_role::Contract, Yard>();
}
