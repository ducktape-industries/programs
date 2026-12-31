//! The `attribution` program, which fills the notifications role: which accounts each program's
//! objects relate to and how strongly each is told, every change to those relations, each
//! account's notices, and the program each change is handed to.
mod alerts;
mod by_trait;
mod carried;
mod kept;
mod panels;
mod program;
mod reader;
mod rings;
mod rules;
mod state;
#[cfg(test)]
mod tests;
mod upgrade;
mod words;

pub use by_trait::describe_by_trait;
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
        Op::Register { .. } => (
            "Register to be handed changes about the accounts whose script calls this program"
                .to_owned(),
            Vec::new(),
        ),
        Op::CarryOn => (
            "Move attribution's older rows on by a page".to_owned(),
            Vec::new(),
        ),
        Op::Report(report) | Op::ReportWorded { report, .. } | Op::ReportDrawn { report, .. } => (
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
        Op::RegisterPanels { .. } => (
            "Register the panels this program shows at a glance".to_owned(),
            Vec::new(),
        ),
        Op::RegisterAsks { .. } => (
            "Register what waits on an account in this program".to_owned(),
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
        Op::AlertMeOf { program, reasons } => (
            match reasons.is_empty() {
                true => format!("Alert me only of what {program} itself alerts me of"),
                false => format!("Alert me of more that {program} tells me"),
            },
            reasons
                .iter()
                .map(|reason| field("reason", Value::text(reason.said())))
                .collect(),
        ),
        Op::KeepQuiet { program, quiet } => (
            match quiet {
                true => format!("Turn the notices of {program} off for me"),
                false => format!("Turn the notices of {program} on for me again"),
            },
            Vec::new(),
        ),
    };
    describe::Description { title, fields }
}
