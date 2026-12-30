//! Whoever fills the halo role is asked what `halo_role` says, and halo answers it.

#[test]
fn answers_what_the_halo_role_is_asked() {
    conformance::answers::<halo_role::Contract, halo::Halo>();
}
