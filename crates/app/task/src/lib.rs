//! The `task` program: one row per piece of work (title, status, owner, requester, NOW), the
//! duck:// resources it links, its append-only steps, and its conversation at `task/<n>`, which
//! conversations opens by asking task's hooks (README.md).
mod attributed;
mod brief;
mod by_trait;
mod discussed;
mod figures;
mod filed;
mod finished;
mod glance;
mod heard;
mod kept;
mod kept_for_others;
mod kept_open;
mod kept_to;
mod nows;
mod panels;
mod program;
mod recommended;
mod rules;
mod said;
mod search;
mod sizes;
mod stages;
mod state;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_kept;
#[cfg(test)]
mod tests_linking;
mod things;
mod upgrade;
mod waits;

sentence::sentences!();

pub use attributed::{REQUESTER, relations};
pub use kept_for_others::describe_by_trait;
pub use program::Task;
pub use task_contract::*;

#[allow(deprecated)]
pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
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
        Op::SetLinkKind { task, link, kind } => (
            format!("Mark a link of task {task}"),
            vec![
                field("link", Value::text(link.clone())),
                field("kind", Value::text(kind.clone())),
            ],
        ),
        Op::SetThreads { on: true } => (
            "Turn threads on in task conversations".to_owned(),
            Vec::new(),
        ),
        Op::SetThreads { on: false } => (
            "Turn threads off in task conversations".to_owned(),
            Vec::new(),
        ),
        Op::SetRules {
            rules: Some(rules), ..
        } => (
            "Write what every task asks of whoever does it".to_owned(),
            vec![field("rules", Value::text(rules.clone()))],
        ),
        Op::SetRules { rules: None, .. } => (
            "Go back to what task itself asks of whoever does one".to_owned(),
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
        Op::OpenSized {
            title,
            links,
            parent,
            size,
            ..
        } => {
            let mut fields = vec![
                field("size", Value::text(size.word())),
                field("links", Value::count(links.len() as u64)),
            ];
            fields.extend((parent.clone()).map(|parent| field("parent", Value::text(parent))));
            (format!("Open task {title:?}"), fields)
        }
        Op::SetSize { task, size } => (
            format!("Say what kind of work is left in task {task}"),
            vec![field("size", Value::text(size.word()))],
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
        Op::AwaitInstead {
            task,
            link,
            awaited,
            ..
        } => (
            format!(
                "Make task {task} ask account {awaited} this in place of what it asks them now"
            ),
            vec![field("link", Value::text(link.clone()))],
        ),
        Op::Hold { task, link, until } => (
            format!("Keep task {task} still until account {until} speaks"),
            vec![field("link", Value::text(link.clone()))],
        ),
        Op::Clear {
            task,
            link,
            account,
            ..
        } => (
            format!("Clear what task {task} asks off account {account}'s list, unanswered"),
            vec![field("link", Value::text(link.clone()))],
        ),
        Op::Recommend {
            task,
            recommended: Some(recommended),
            ..
        } => {
            let parts: Vec<&str> = (recommended.parts.iter())
                .map(|part| part.name.as_str())
                .collect();
            (
                format!("Recommend an answer to what task {task} asks"),
                vec![
                    field("answer", Value::text(recommended.answer.clone())),
                    field("parts", Value::text(parts.join(", "))),
                ],
            )
        }
        Op::Recommend {
            task,
            recommended: None,
            ..
        } => (
            format!("Take back the answer recommended to what task {task} asks"),
            Vec::new(),
        ),
        Op::Answer {
            task,
            recommended,
            takes,
            ..
        } => (
            format!("Answer what task {task} asks"),
            vec![
                field("answer", Value::text(recommended.answer.clone())),
                field("parts", Value::text(takes.join(", "))),
            ],
        ),
        Op::KeepOpen { task, until } => match until {
            Some(until) => (
                format!("Keep task {task} open"),
                vec![field("until this is over", Value::text(until.clone()))],
            ),
            None => (format!("Let task {task} be finished"), Vec::new()),
        },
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
