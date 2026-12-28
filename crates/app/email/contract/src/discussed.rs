use crate::MailboxId;

pub const MAILBOX: &str = "mailbox";

pub fn resource(program: &str, mailbox: MailboxId) -> conversations_contract::Resource {
    conversations_contract::Resource::new(program, MAILBOX, &mailbox.to_string())
}
