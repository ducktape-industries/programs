//! What the dialogs that report, block and suspend someone say, and the lines a view shows of
//! whom they stopped.
use view::prelude::*;

pub const REPORT: Words = crate::sentences::report;
pub const REPORT_MESSAGE: Words = crate::sentences::report_message;
pub const BLOCK: Words = crate::sentences::block;
pub const UNBLOCK: Words = crate::sentences::unblock;
pub const SUSPEND: Words = crate::sentences::suspend;
pub const RESUME: Words = crate::sentences::resume;
pub const BLOCKED: Words = crate::sentences::blocked;
pub const SUSPENDED: Words = crate::sentences::suspended;
pub const CANCEL: Words = crate::sentences::cancel;

pub(crate) const UNBLOCKED: Words = crate::sentences::unblocked;
pub(crate) const RESUMED: Words = crate::sentences::resumed;
pub(crate) const REPORT_THIS_MESSAGE: Words = crate::sentences::report_this_message;
pub(crate) const NOTE: Words = crate::sentences::what_is_wrong_with_it;
pub(crate) const SEND: Words = crate::sentences::send_report;
pub(crate) const SENT: Words = crate::sentences::report_sent;
pub(crate) const DONE: Words = crate::sentences::done;

pub fn block(name: &str) -> String {
    say!(block_name, name)
}

pub fn suspend(name: &str) -> String {
    say!(suspend_name, name)
}

pub(crate) fn report(name: &str) -> String {
    say!(report_name, name)
}

pub(crate) fn ask_block(name: &str) -> String {
    say!(ask_to_block_name, name)
}

pub(crate) fn ask_suspend(name: &str) -> String {
    say!(ask_to_suspend_name, name)
}

pub(crate) fn blocked_now(name: &str) -> String {
    say!(name_is_blocked, name)
}

pub(crate) fn suspended_now(name: &str) -> String {
    say!(name_is_suspended, name)
}

pub fn resume(name: &str) -> String {
    say!(resume_name, name)
}

pub fn blocked(name: &str) -> String {
    say!(you_blocked_name_their_messages, name)
}

pub fn suspended(name: &str, network: &str) -> String {
    say!(name_cant_post_sign_or, name, network)
}

pub(crate) fn who_sees_a_message(network: &str) -> String {
    say!(people_who_run_network_see, network)
}

pub(crate) fn who_sees_a_sealed_message(network: &str) -> String {
    say!(this_conversation_is_sealed_so, network)
}

pub(crate) fn who_sees_an_account(network: &str) -> String {
    say!(people_who_run_network_see_account, network)
}

pub(crate) fn what_they_can_do(network: &str, message: bool) -> String {
    match message {
        true => say!(people_who_run_network_can, network),
        false => say!(people_who_run_network_can_suspend, network),
    }
}

pub(crate) const WHAT_A_BLOCK_DOES: Words = crate::sentences::their_messages_are_hidden_from;

pub(crate) fn what_a_suspension_does(name: &str, network: &str) -> String {
    say!(name_and_any_agents_they, name, network)
}
