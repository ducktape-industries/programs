//! The `release` program: a network publishes prebuilt program, view, core and web releases in named
//! channels, and the networks that follow a channel take each release, fetch its bytes once and
//! apply it themselves or ring the account they named (README: the release's state machine).
#[macro_use(say)]
extern crate sentence as _;

mod along;
mod bundles;
mod by_trait;
mod checksum;
mod codes;
mod coming;
mod composing;
mod confirming;
mod core_here;
mod newer_rules;
mod offered;
mod program;
mod rules;
mod state;
mod telling;
#[cfg(test)]
mod tests;
mod upgrade;
mod wanted;

pub use program::Release;
pub use release_contract::*;

sentence::sentences!();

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
        Op::Follow {
            link,
            channel,
            auto,
            ..
        } => (
            match auto {
                true => {
                    format!("Follow {channel} over link {link} and install what it sends by itself")
                }
                false => format!("Follow {channel} over link {link}"),
            },
            Vec::new(),
        ),
        Op::Unfollow { link, channel } => (
            format!("Stop following {channel} over link {link}"),
            Vec::new(),
        ),
        Op::FollowNetwork {
            network,
            channel,
            auto,
            ..
        } => (
            match auto {
                true => format!(
                    "Follow {channel} of a linked workspace, or of one as soon as it is linked, and install what it sends by itself"
                ),
                false => format!(
                    "Follow {channel} of a linked workspace, or of one as soon as it is linked"
                ),
            },
            vec![field("network", Value::Hash(network.to_vec()))],
        ),
        Op::UnfollowNetwork { network, channel } => (
            format!("Stop following {channel} of a workspace"),
            vec![field("network", Value::Hash(network.to_vec()))],
        ),
        Op::Settings {
            link,
            channel,
            auto,
            ..
        } => (
            match auto {
                true => format!("Install what {channel} sends over link {link} by itself"),
                false => {
                    format!("Leave what {channel} sends over link {link} for a person to install")
                }
            },
            Vec::new(),
        ),
        Op::SettingsEdit {
            link,
            channel,
            auto,
            ring,
        } => {
            let applied = match auto {
                Some(true) => Some("install what it sends by itself"),
                Some(false) => Some("leave what it sends for a person to install"),
                None => None,
            };
            let told = match ring {
                Some(Ring::Nobody) => Some("tell nobody of it".to_owned()),
                Some(Ring::Account(account)) => Some(format!("tell account {account} of it")),
                None => None,
            };
            let changes: Vec<String> = applied.map(str::to_owned).into_iter().chain(told).collect();
            let changes = match changes.is_empty() {
                true => "change nothing".to_owned(),
                false => changes.join(", and "),
            };
            (
                format!("For {channel} over link {link}: {changes}"),
                Vec::new(),
            )
        }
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
        Op::OriginTold { arrival, .. } => (
            format!("What the workspace arrived release {arrival} came from says of the code here"),
            Vec::new(),
        ),
        Op::Carried { arrival, .. } => (format!("Bytes of arrived release {arrival}"), Vec::new()),
        Op::GoLatest { .. } => ("Apply every update waiting for a go".to_owned(), Vec::new()),
        #[allow(deprecated)]
        Op::Settle { arrival } => (
            format!("Read where arrived release {arrival} stands"),
            Vec::new(),
        ),
        #[allow(deprecated)]
        Op::SetEnded { arrival, .. } => (
            format!("How the Set of arrived release {arrival} ended"),
            Vec::new(),
        ),
        Op::Taken { channel, link, .. } => (
            format!("What link {link} made of a release of {channel}"),
            Vec::new(),
        ),
        Op::BundleTaken { channel, link, .. } => (
            format!("That link {link} heard that {channel} goes together"),
            Vec::new(),
        ),
        Op::Announced(activity) => (format!("Hear activity {}", activity.n), Vec::new()),
        Op::Judge { arrival } => (format!("Judge arrived release {arrival}"), Vec::new()),
        Op::JudgeRefused { arrival, .. } => (
            format!("Arrived release {arrival} could not be judged"),
            Vec::new(),
        ),
        Op::Bundle { channel, note } => (
            format!("Say that what {channel} carries goes together"),
            vec![field("note", Value::text(note.clone()))],
        ),
        Op::SendBundle { channel } => (
            format!("Tell the next followers of {channel} that it goes together"),
            Vec::new(),
        ),
        Op::AskForVotes { link, channel } => (
            format!("Ask for approval of what {channel} brought over link {link}"),
            Vec::new(),
        ),
        Op::NotAsked { link, channel, .. } => (
            format!(
                "The validators could not be asked for what {channel} brought over link {link}"
            ),
            Vec::new(),
        ),
        Op::AskToBeLet => (
            "Ask for approval to install what automatic updates bring".to_owned(),
            Vec::new(),
        ),
        Op::CarryOn => (
            "Move release's older rows on by a page".to_owned(),
            Vec::new(),
        ),
        Op::Hear { .. } => (
            "Begin to hear what programs and valset announce".to_owned(),
            Vec::new(),
        ),
    };
    describe::Description { title, fields }
}
