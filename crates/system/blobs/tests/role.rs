//! Whoever fills the blobs role is asked what `blobs_role` says, and blobs answers it.

#[test]
fn answers_what_the_blobs_role_is_asked() {
    conformance::answers::<blobs_role::Contract, blobs::Blobs>();
}
