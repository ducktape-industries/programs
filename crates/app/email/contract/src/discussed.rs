use crate::MailboxId;

pub const MAILBOX: &str = "mailbox";

pub fn resource(program: &str, mailbox: MailboxId) -> resource_trait::Resource {
    resource_trait::Resource::new(program, MAILBOX, &mailbox.to_string())
}
