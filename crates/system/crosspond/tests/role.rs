//! Whoever fills the crosspond role is asked what `crosspond_role` says, and crosspond answers it.

#[test]
fn answers_what_the_crosspond_role_is_asked() {
    conformance::answers::<crosspond_role::Contract, crosspond::Crosspond>();
}
