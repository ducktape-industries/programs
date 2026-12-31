//! The `quickchat` program: one row per quickchat (who opened it, its agent, its title and who
//! titled it last), each account's quickchats newest first, the one it has going with each agent, the
//! key a person's devices make for theirs (`keyed`), and the hooks conversations asks of a quickchat's
//! conversation at `quickchat/<n>`, its agent hearing it whole (README.md).
mod by_trait;
mod called;
mod discussed;
mod keyed;
mod program;
mod rules;
mod state;
#[cfg(test)]
mod tests;
mod things;
mod upgrade;

pub use by_trait::describe_by_trait;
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
        Op::Say { agent, .. } => (
            "Say something in the quickchat going with an agent".to_owned(),
            vec![field("agent", Value::count(*agent))],
        ),
        Op::GoOn { agent } => (
            "Go on in the quickchat with an agent".to_owned(),
            vec![field("agent", Value::count(*agent))],
        ),
        Op::Renew { quickchat } => (
            format!("Start afresh after quickchat {quickchat}"),
            Vec::new(),
        ),
        Op::OpenFor {
            agent, is_aside, ..
        } => {
            let title = match is_aside {
                true => "Open a quickchat kept off the list",
                false => "Open a quickchat",
            };
            let fields = vec![field("agent", Value::count(*agent))];
            (title.to_owned(), fields)
        }
        Op::MakeKey { quickchat } => (
            format!("Have a key made for quickchat {quickchat}"),
            Vec::new(),
        ),
        Op::Name { quickchat, .. } => {
            (format!("Name quickchat {quickchat}, encrypted"), Vec::new())
        }
        Op::CarryOn => (
            "Move quickchat's older rows on by a page".to_owned(),
            Vec::new(),
        ),
        #[allow(deprecated)]
        Op::Register => ("Register quickchat's hooks".to_owned(), Vec::new()),
    };
    describe::Description { title, fields }
}
