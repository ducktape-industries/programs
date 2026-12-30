//! Whoever fills the awaits role is asked what `awaits_role` says, and awaits answers it.

#[test]
fn answers_what_the_awaits_role_is_asked() {
    conformance::answers::<awaits_role::Contract, awaits::Awaits>();
}
