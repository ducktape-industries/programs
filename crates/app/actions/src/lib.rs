//! The `actions` program, forge's CI: it hears forge's ref moves and changes opened, reads the
//! workflows at that commit (`workflow.rs`), queues a check per job, offers each to the runners
//! whose labels cover it (`rules.rs`), and records how the runner that claimed it says it ended.
mod kept;
mod program;
mod rules;
mod state;
#[cfg(test)]
mod tests;
mod workflow;

pub use actions_contract::*;
pub use program::Actions;

// Where a repository keeps its workflows, one TOML file each.
pub const WORKFLOWS: &str = ".forge/workflows";

// What the subscriptions role puts before each activity it hands actions: `Op::Announced`'s tag.
pub fn announced_as() -> Vec<u8> {
    vec![11]
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let check = |id: &u64| field("check", Value::count(*id));
    let (title, fields) = match op {
        Op::Watched(forge_contract::Watched::Moved {
            repo, reference, ..
        }) => (
            format!("Hear {} move in {repo}", String::from_utf8_lossy(reference)),
            Vec::new(),
        ),
        Op::Watched(forge_contract::Watched::Opened { repo, n, .. }) => {
            (format!("Hear change {repo}#{n} open"), Vec::new())
        }
        Op::Watched(forge_contract::Watched::Closed { repo, n, .. }) => {
            (format!("Hear change {repo}#{n} close"), Vec::new())
        }
        Op::Watched(forge_contract::Watched::Merged { repo, n, .. }) => {
            (format!("Hear change {repo}#{n} merge"), Vec::new())
        }
        Op::Watched(forge_contract::Watched::Dispatched {
            repo, event_type, ..
        }) => (
            format!("Hear {event_type} dispatched in {repo}"),
            Vec::new(),
        ),
        Op::Watched(forge_contract::Watched::Reviewed { repo, n, .. }) => {
            (format!("Hear change {repo}#{n} reviewed"), Vec::new())
        }
        Op::Watched(forge_contract::Watched::Status { repo, commit, .. }) => {
            (format!("Hear a status on {repo} at {commit}"), Vec::new())
        }
        Op::Watched(forge_contract::Watched::Edited { repo, n, .. }) => {
            (format!("Hear change {repo}#{n} edited"), Vec::new())
        }
        Op::Watched(forge_contract::Watched::Head { repo, n, .. }) => {
            (format!("Hear change {repo}#{n} move its head"), Vec::new())
        }
        Op::Watched(forge_contract::Watched::Staged { repo, n, .. }) => {
            (format!("Hear change {repo}#{n} staged"), Vec::new())
        }
        Op::Watched(forge_contract::Watched::Left { repo, n, .. }) => (
            format!("Hear change {repo}#{n} leave its merge line"),
            Vec::new(),
        ),
        Op::Trigger { repo, commit } => (
            format!("Run the workflows of {repo}"),
            vec![field("commit", Value::text(commit))],
        ),
        Op::Register { labels, .. } if labels.is_empty() => {
            ("Stop running checks".to_owned(), Vec::new())
        }
        Op::Register { labels, .. } => (
            "Run checks".to_owned(),
            vec![field(
                "labels",
                Value::List(labels.iter().map(Value::text).collect()),
            )],
        ),
        Op::Claim { check: id } => (format!("Claim check {id}"), vec![check(id)]),
        Op::Report {
            check: id,
            state,
            summary,
            ..
        } => (
            format!("Report check {id} {}", state.word()),
            vec![check(id), field("summary", Value::text(summary))],
        ),
        Op::Rerun { check: id } => (format!("Run check {id} again"), vec![check(id)]),
        Op::Preview { repo, n } => (format!("Preview change {repo}#{n}"), Vec::new()),
        Op::Outputs { check: id, files } => (
            format!("Record check {id}'s outputs"),
            vec![check(id), field("files", Value::count(files.len() as u64))],
        ),
        Op::ReleaseOldOutputs => ("Let go of the outputs held per lane".to_owned(), Vec::new()),
        Op::Migrate { limit } => (
            format!("Delete up to {limit} time-limit rows"),
            vec![field("limit", Value::count(u64::from(*limit)))],
        ),
        Op::Retire { from } => (
            format!("Start no run from block {from}"),
            vec![field("from", Value::count(*from))],
        ),
        Op::Announced(activity) => (format!("Hear activity {}", activity.n), Vec::new()),
    };
    describe::Description { title, fields }
}
