//! The `release` program: a network publishes prebuilt program, view, core and web releases in named
//! channels, and the networks that follow a channel take each release, fetch its bytes once and
//! apply it themselves or ring the account they named (README: the release's state machine).
mod program;
mod rules;
mod state;
#[cfg(test)]
mod tests;

pub use program::Release;
pub use release_contract::*;

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::Publish {
            channel,
            what,
            note,
            ..
        } => (
            format!("Publish {} in {channel}", what.subject()),
            vec![field("note", Value::text(note.clone()))],
        ),
        Op::Follow { link, channel, .. } => {
            (format!("Follow {channel} over link {link}"), Vec::new())
        }
        Op::Unfollow { link, channel } => (
            format!("Stop following {channel} over link {link}"),
            Vec::new(),
        ),
        Op::Settings { channel, auto, .. } => (
            format!("Apply {channel}'s releases by themselves: {auto}"),
            Vec::new(),
        ),
        Op::Source {
            subject, channel, ..
        } => (format!("Take {subject} from {channel}"), Vec::new()),
        Op::Go { arrival } => (format!("Apply arrived release {arrival}"), Vec::new()),
        Op::Withdraw { arrival } => (format!("Withdraw arrived release {arrival}"), Vec::new()),
        Op::Send { channel, n } => (format!("Send release {n} of {channel}"), Vec::new()),
        Op::CatchUp { channel, link } => (
            format!("Send {channel}'s releases to link {link}"),
            Vec::new(),
        ),
        Op::Answered { channel, .. } => (format!("Answer about {channel}"), Vec::new()),
        Op::Carried { arrival, .. } => (format!("Bytes of arrived release {arrival}"), Vec::new()),
        Op::GoLatest { .. } => ("Apply every update waiting for a go".to_owned(), Vec::new()),
        Op::Settle { arrival } => (
            format!("Read whether arrived release {arrival} landed"),
            Vec::new(),
        ),
        Op::SetEnded { arrival, .. } => (
            format!("How the Set of arrived release {arrival} ended"),
            Vec::new(),
        ),
        Op::Taken { channel, link, .. } => (
            format!("What link {link} made of a release of {channel}"),
            Vec::new(),
        ),
    };
    describe::Description { title, fields }
}
