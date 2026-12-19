//! The words a notice is shown in, the same on every reader: the reason it was told for, or who
//! said its message and that message's first line, as the reader read them from its program.
use conversations_contract::attributed::{CHANNEL, DIRECT, HERE, THREAD, WATCH};
use notifications_contract::Reason;

#[cfg(test)]
mod tests;

/// A notice's message as its reader read it: its author's name, none for a system account.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Said {
    pub by: Option<String>,
    pub text: String,
}

pub fn body(reason: &Reason, said: Option<&Said>) -> String {
    let told = told_for(reason);
    let Some(said) = said else {
        return told;
    };
    let line = said.text.lines().next().unwrap_or_default();
    match &said.by {
        _ if told.is_empty() => told,
        None if line.is_empty() => told,
        None => line.to_owned(),
        Some(by) if line.is_empty() => format!("{by}: {told}"),
        Some(by) => format!("{by}: {line}"),
    }
}

fn told_for(reason: &Reason) -> String {
    match reason {
        Reason::Mention => "Mentioned you".into(),
        Reason::Assignment => "Assigned to you".into(),
        Reason::Authorship | Reason::Ownership => "Yours".into(),
        Reason::Credit => "Credited to you".into(),
        Reason::Result => "A result for you".into(),
        Reason::Report => "A report for you".into(),
        Reason::Defined(word) => match word.as_str() {
            DIRECT => "Sent you a message".into(),
            THREAD => "Replied in a thread you are in".into(),
            WATCH => "New in a conversation you watch".into(),
            CHANNEL => "Called everyone in the room".into(),
            HERE => "Called everyone here".into(),
            other => other.to_owned(),
        },
    }
}
