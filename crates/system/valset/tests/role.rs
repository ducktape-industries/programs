//! Whoever fills the validators role is asked what `validators_role` says, and valset answers it.

#[test]
fn answers_what_the_validators_role_is_asked() {
    conformance::answers::<validators_role::Contract, valset::Valset>();
}
