//! The `attribution` program, which fills the notifications role: which accounts each program's
//! objects relate to and how strongly each is told, every change to those relations, each
//! account's notices, and the program each change is handed to.
mod kept;
mod program;
mod reader;
mod rules;
mod state;
#[cfg(test)]
mod tests;
mod words;

pub use notifications_contract::*;
pub use program::Attribution;

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let object_of = |object: &Object| {
        field(
            "object",
            Value::text(format!("{}/{}", object.kind(), object.id())),
        )
    };
    let accounts = |recipients: Vec<AccountNumber>| {
        field(
            "recipients",
            Value::List(recipients.into_iter().map(Value::Account).collect()),
        )
    };
    let attributed = |update: &Update| {
        accounts(
            update
                .relations
                .iter()
                .map(|relation| relation.recipient)
                .collect(),
        )
    };
    let reported = |report: &Report| {
        accounts(
            report
                .relations
                .iter()
                .map(|relation| relation.recipient)
                .collect(),
        )
    };
    let (title, fields) = match op {
        Op::Attribute(update) => (
            format!("Attribute revision {}", update.revision),
            vec![object_of(&update.object), attributed(update)],
        ),
        Op::AttributeBatch { updates } => (
            format!("Attribute {} objects", updates.len()),
            updates
                .iter()
                .map(|update| object_of(&update.object))
                .collect(),
        ),
        Op::Register { .. } => (
            "Register to be handed changes about the accounts whose script calls this program"
                .to_owned(),
            Vec::new(),
        ),
        Op::Migrate { height, rows } => {
            let (table, first, last) = match rows {
                Rows::Objects { first, last } => {
                    let at = |(program, kind, id): &(ProgramId, String, String)| {
                        format!("{program}/{kind}/{id}")
                    };
                    ("objects", first.as_ref().map(at), last.as_ref().map(at))
                }
                Rows::Of { first, last } => {
                    let at = |(program, kind, id, seq): &(ProgramId, String, String, u64)| {
                        format!("{program}/{kind}/{id} change {seq}")
                    };
                    (
                        "changes by object",
                        first.as_ref().map(at),
                        last.as_ref().map(at),
                    )
                }
                Rows::Registered { first, last } => {
                    ("registered programs", first.clone(), last.clone())
                }
            };
            let bound = |bound: Option<String>, open: &str| {
                Value::text(bound.unwrap_or_else(|| open.to_owned()))
            };
            (
                format!("Migrate · {table}"),
                vec![
                    field("height", Value::text(height.to_string())),
                    field("first", bound(first, "the first")),
                    field("last", bound(last, "the last")),
                ],
            )
        }
        Op::Index { limit } => (
            format!("Index the relations each account holds · {limit} objects"),
            Vec::new(),
        ),
        Op::Report(report) | Op::ReportWorded { report, .. } => (
            format!("Report revision {}", report.revision),
            vec![object_of(&report.object), reported(report)],
        ),
        Op::ReportBatch { reports } => (
            format!("Report {} objects", reports.len()),
            reports
                .iter()
                .map(|report| object_of(&report.object))
                .collect(),
        ),
        Op::IndexNotices { limit } => (
            format!("Index the notices each account holds · {limit} changes"),
            Vec::new(),
        ),
        Op::Received { through } => (
            format!("Received my notices through change {through}"),
            Vec::new(),
        ),
        Op::Read { reads, .. } => (
            format!("Tell my other devices how far I read ({})", reads.len()),
            Vec::new(),
        ),
    };
    describe::Description { title, fields }
}
