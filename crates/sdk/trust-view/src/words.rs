//! What the dialogs that report, block and suspend someone say, and the lines a view shows of
//! whom they stopped.
pub const REPORT: &str = "Report";
pub const REPORT_MESSAGE: &str = "Report message";
pub const BLOCK: &str = "Block";
pub const UNBLOCK: &str = "Unblock";
pub const SUSPEND: &str = "Suspend";
pub const RESUME: &str = "Resume";
pub const BLOCKED: &str = "Blocked";
pub const SUSPENDED: &str = "Suspended";
pub const CANCEL: &str = "Cancel";

pub(crate) const UNBLOCKED: &str = "Unblocked";
pub(crate) const RESUMED: &str = "Resumed";
pub(crate) const REPORT_THIS_MESSAGE: &str = "Report this message";
pub(crate) const NOTE: &str = "What is wrong with it? (optional)";
pub(crate) const SEND: &str = "Send report";
pub(crate) const SENT: &str = "Report sent";
pub(crate) const DONE: &str = "Done";

pub fn block(name: &str) -> String {
    format!("{BLOCK} {name}")
}

pub fn suspend(name: &str) -> String {
    format!("{SUSPEND} {name}")
}

pub fn resume(name: &str) -> String {
    format!("{RESUME} {name}")
}

pub fn blocked(name: &str) -> String {
    format!(
        "You blocked {name}. Their messages are hidden from you, and they can’t message, mention or call you."
    )
}

pub fn suspended(name: &str, network: &str) -> String {
    format!("{name} can’t post, sign or call until someone who runs {network} resumes the account.")
}

pub(crate) fn who_sees_a_message(network: &str) -> String {
    format!(
        "The people who run {network} see the message, who sent it, and your name and note. Notes are kept on the network, where anyone can read them."
    )
}

pub(crate) fn who_sees_a_sealed_message(network: &str) -> String {
    format!(
        "This conversation is sealed, so the people who run {network} see who sent the message, and your name and note, not what it says. Notes are kept on the network, where anyone can read them."
    )
}

pub(crate) fn who_sees_an_account(network: &str) -> String {
    format!(
        "The people who run {network} see the account, and your name and note. Notes are kept on the network, where anyone can read them."
    )
}

pub(crate) fn what_they_can_do(network: &str, message: bool) -> String {
    match message {
        true => format!(
            "The people who run {network} can take the message down or suspend the account."
        ),
        false => format!("The people who run {network} can suspend the account."),
    }
}

pub(crate) const WHAT_A_BLOCK_DOES: &str = "Their messages are hidden from you, and they can’t message, mention or call you. Everyone else still sees them. You can unblock them in Account.";

pub(crate) fn what_a_suspension_does(name: &str, network: &str) -> String {
    format!(
        "{name} and any agents they manage can’t post, sign or call until you or someone else who runs {network} resumes the account."
    )
}
