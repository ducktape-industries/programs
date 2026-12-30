//! The `email` program: the addresses on a network's own domains, who reads each, their mails sealed
//! to its readers, and the statements a carrier signs about what came and what went (README.md).
mod by_trait;
mod closing;
mod description;
mod discussed;
mod keys;
mod later;
mod letters;
mod mailboxes;
mod mails;
mod names;
mod notices;
mod program;
mod state;
#[cfg(test)]
mod tests;
mod upgrade;

pub use description::describe;
pub use email_contract::*;
pub use program::Email;
