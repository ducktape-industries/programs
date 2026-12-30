//! Whoever fills the programs role is asked what `programs_role` says, and programs answers it.

#[test]
fn answers_what_the_programs_role_is_asked() {
    conformance::answers::<programs_role::Contract, programs::Programs>();
}
