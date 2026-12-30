//! Whoever fills the scheduler role is asked what `scheduler_role` says, and scheduler answers it.

#[test]
fn answers_what_the_scheduler_role_is_asked() {
    conformance::answers::<scheduler_role::Contract, scheduler::Scheduler>();
}
