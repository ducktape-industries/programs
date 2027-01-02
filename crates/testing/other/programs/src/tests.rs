//! The programs role's suite on this second program.
use super::*;

#[test]
fn fills_the_programs_role() {
    conformance::programs::run::<Register>();
}

#[test]
fn answers_what_the_programs_role_is_asked() {
    conformance::answers::<programs_role::Contract, Register>();
}
