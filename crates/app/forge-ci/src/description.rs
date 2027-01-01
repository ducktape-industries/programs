//! An op as a person reads it before signing it: a title and its fields.
use describe::{Description, Value, field};
use forge_ci_contract::Op;
use forge_contract::Watched;

use crate::runs::{Started, short};

pub fn describe(op: &Op) -> Description {
    let (title, fields) = match op {
        Op::Enroll { repo, .. } => (
            format!("Run {repo}'s workflows on this workspace"),
            vec![field("repository", Value::Text(repo.clone()))],
        ),
        Op::Withdraw { repo } => (
            format!("Stop running {repo}'s workflows on this workspace"),
            vec![field("repository", Value::Text(repo.clone()))],
        ),
        Op::Trigger { repo, commit } => (
            format!("Run {repo}'s workflows at {}", short(commit)),
            vec![
                field("repository", Value::Text(repo.clone())),
                field("commit", Value::Text(commit.clone())),
            ],
        ),
        Op::Start { repo, change } => (
            format!("Start the checks of change {change} in {repo}"),
            vec![
                field("repository", Value::Text(repo.clone())),
                field("change", Value::count(*change)),
            ],
        ),
        Op::Rerun { check } => (format!("Run check {check} again"), of(*check)),
        Op::Stop { run } => (
            format!("Stop run {run}"),
            vec![field("run", Value::count(*run))],
        ),
        Op::Claim { check, .. } => (format!("Take check {check} to run it"), of(*check)),
        Op::Untaken { check, .. } => (
            format!("Say that nobody is there to take check {check}"),
            of(*check),
        ),
        Op::Report {
            check,
            ended,
            summary,
            ..
        } => {
            let mut fields = of(*check);
            fields.push(field("ended", Value::Text(format!("{ended:?}"))));
            fields.push(field("summary", Value::Text(summary.clone())));
            (format!("Say how check {check} ended"), fields)
        }
        Op::Heard(event) => (format!("Hear {}", said(event)), Vec::new()),
        Op::Act { event } => (format!("Act on {}", said(event)), Vec::new()),
        Op::Make { event } => (
            format!("Start and end checks for {}", said(event)),
            Vec::new(),
        ),
        Op::Happened { events } => (
            format!(
                "Hear {}",
                events.iter().map(said).collect::<Vec<_>>().join(", ")
            ),
            Vec::new(),
        ),
        Op::ActFor { event, .. } => (format!("Act on {}", said(event)), Vec::new()),
        Op::NotActed { event, refused, .. } => (
            format!("Say that {} was not acted on", said(event)),
            vec![field("why", Value::Text(refused.refusal.sentence.clone()))],
        ),
        Op::Told { check, .. } => (format!("Say how check {check} goes"), of(*check)),
        Op::Hand { check } => (format!("Hand check {check} to its runner"), of(*check)),
        Op::StartAnnounced { repo, address } => (
            format!("Start {repo}'s workflows that listen"),
            vec![field("where", Value::Text(address.clone()))],
        ),
        Op::NotStarted {
            repo,
            address,
            refused,
        } => (
            format!("Say that {repo}'s workflows that listen did not start"),
            vec![
                field("where", Value::Text(address.clone())),
                field("why", Value::Text(refused.refusal.sentence.clone())),
            ],
        ),
    };
    Description { title, fields }
}

fn of(check: u64) -> Vec<describe::Field> {
    vec![field("check", Value::count(check))]
}

fn said(event: &Watched) -> String {
    match Started::of(event) {
        Some(started) => format!("an event of {} at {}", started.repo, short(&started.commit)),
        None => "an event of a repository".to_owned(),
    }
}
