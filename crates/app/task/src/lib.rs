//! The `task` program: one row per piece of work (title, status, owner, requester, NOW), the
//! duck:// resources it links, its append-only steps, and its conversation at `task/<n>`, which
//! conversations opens by asking task's hooks (README.md).
mod attributed;
mod brief;
mod discussed;
mod filed;
mod glance;
mod heard;
mod kept;
mod nows;
mod panels;
mod program;
mod rules;
mod said;
mod search;
mod stages;
mod state;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_kept;
#[cfg(test)]
mod tests_linking;
mod upgrade;
mod waits;

pub use attributed::{REQUESTER, relations};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use program::Task;
pub use task_contract::*;

/// The program's params: the number the first task takes (1 if none).
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Params {
    pub first: TaskId,
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::Create { title, links, .. } => (
            format!("Open task {title:?}"),
            vec![field("links", Value::count(links.len() as u64))],
        ),
        Op::SetNow { task, now } => (
            format!("Set task {task}'s NOW"),
            vec![field("now", Value::text(now.clone()))],
        ),
        Op::SetStatus { task, status } => (format!("Set task {task} {status:?}"), Vec::new()),
        Op::Assign { task, .. } => (format!("Assign task {task}"), Vec::new()),
        Op::Retitle { task, title } => (
            format!("Rename task {task}"),
            vec![field("title", Value::text(title.clone()))],
        ),
        Op::Link { task, link } => (
            format!("Link to task {task}"),
            vec![field("link", Value::text(link.clone()))],
        ),
        Op::Unlink { task, link } => (
            format!("Unlink from task {task}"),
            vec![field("link", Value::text(link.clone()))],
        ),
        Op::Note { task, text } => (
            format!("Note on task {task}"),
            vec![field("note", Value::text(text.clone()))],
        ),
        Op::Open { title, links, .. } => (
            format!("Open task {title:?}"),
            vec![field("links", Value::count(links.len() as u64))],
        ),
        Op::SetBrief { task, brief } | Op::WriteBrief { task, brief, .. } => (
            format!("Set task {task}'s brief"),
            vec![field("brief", Value::text(brief.clone()))],
        ),
        Op::Forged(_) => (
            "Refused: tell tasks of a change event".to_owned(),
            Vec::new(),
        ),
        Op::Posted(_) => ("Refused: tell tasks of a post".to_owned(), Vec::new()),
        Op::Hear { limit } => (
            "Hear events for linked resources".to_owned(),
            vec![field("limit", Value::count(u64::from(*limit)))],
        ),
        Op::Index { limit } => (
            "Report open tasks to attribution".to_owned(),
            vec![field("limit", Value::count(u64::from(*limit)))],
        ),
        Op::SetLinkKind { task, link, kind } => (
            format!("Mark a link of task {task}"),
            vec![
                field("link", Value::text(link.clone())),
                field("kind", Value::text(kind.clone())),
            ],
        ),
        Op::FileByStatus { limit } => (
            "File tasks by status".to_owned(),
            vec![field("limit", Value::count(u64::from(*limit)))],
        ),
        Op::SetThreads { on: true } => (
            "Turn threads on in task conversations".to_owned(),
            Vec::new(),
        ),
        Op::SetThreads { on: false } => (
            "Turn threads off in task conversations".to_owned(),
            Vec::new(),
        ),
        Op::Hand {
            task,
            owner,
            conversation,
        } => (
            format!("Hand task {task} to account {owner}, conversation {conversation}"),
            vec![
                field("task", Value::count(u64::from(*task))),
                field("conversation", Value::count(*conversation)),
            ],
        ),
        Op::WithdrawPostNotices { limit } => (
            "Delete the notices once sent for posts".to_owned(),
            vec![field("limit", Value::count(u64::from(*limit)))],
        ),
        Op::OpenUnder {
            title,
            links,
            parent,
            ..
        } => (
            format!("Open task {title:?} under {parent}"),
            vec![
                field("links", Value::count(links.len() as u64)),
                field("parent", Value::text(parent.clone())),
            ],
        ),
        Op::RegisterExisting { .. } => (
            "Register the tasks opened before with the workspace".to_owned(),
            Vec::new(),
        ),
        Op::Kept { rest } => (format!("Retell who reads task {rest}"), Vec::new()),
        Op::Await { task, link, .. } => (
            format!("Make task {task} wait on a link"),
            vec![field("link", Value::text(link.clone()))],
        ),
        Op::AwaitAlso { task, link, .. } => (
            format!("Make task {task} wait on one more link"),
            vec![field("link", Value::text(link.clone()))],
        ),
        Op::Announced(activity) => (
            format!("Hear activity {}", activity.n),
            vec![field("activity", Value::count(activity.n))],
        ),
        Op::SetStages { task, stages, .. } | Op::WriteStages { task, stages, .. } => {
            let names: Vec<&str> = stages.iter().map(|stage| stage.name.as_str()).collect();
            (
                format!("Set task {task}'s stages"),
                vec![field("stages", Value::text(names.join(", ")))],
            )
        }
        Op::ReachStage { task, at } | Op::ReachNamedStage { task, at, .. } => (
            format!("Move task {task} to another stage"),
            vec![field("stage", Value::count(u64::from(*at)))],
        ),
        Op::CarryOn => ("Move task's older rows on by a page".to_owned(), Vec::new()),
    };
    describe::Description { title, fields }
}
