//! The `quickchat` program: one row per quickchat (who opened it, its agent, its title and who
//! titled it last), each account's quickchats newest first, and the hooks conversations asks of a
//! quickchat's conversation at `quickchat/<n>`, its agent hearing it whole (README.md).
mod discussed;
mod program;
mod rules;
mod state;
#[cfg(test)]
mod tests;
mod things;

pub use program::Quickchat;
pub use quickchat_contract::*;

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::Open { agent } => (
            "Open a quickchat".to_owned(),
            vec![field("agent", Value::count(*agent))],
        ),
        Op::Retitle { quickchat, title } => (
            format!("Name quickchat {quickchat}"),
            vec![field("title", Value::text(title.clone()))],
        ),
        Op::Ask { agent, .. } => (
            "Ask in a new quickchat".to_owned(),
            vec![field("agent", Value::count(*agent))],
        ),
        Op::AskAside { agent, .. } => (
            "Ask in a quickchat kept off the list".to_owned(),
            vec![field("agent", Value::count(*agent))],
        ),
        #[allow(deprecated)]
        Op::Register => ("Register quickchat's hooks".to_owned(), Vec::new()),
    };
    describe::Description { title, fields }
}
