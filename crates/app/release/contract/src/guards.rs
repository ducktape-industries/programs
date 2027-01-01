//! Which of release's ops count, so that an account with a guard (`identity_role::by_guard`) does them only
//! signed by one: a go, which changes the code of an app here in that person's name, and a publish, which
//! hands code to other networks for good.
use crate::Op;

/// The vote alone turns `auto` on, and what a follow without it brings waits for a go or the vote.
#[allow(deprecated)]
pub fn counts(op: &Op) -> bool {
    match op {
        Op::Go { .. } | Op::GoLatest { .. } | Op::Publish { .. } => true,
        Op::Follow { .. }
        | Op::Unfollow { .. }
        | Op::Settings { .. }
        | Op::Source { .. }
        | Op::Withdraw { .. }
        | Op::Send { .. }
        | Op::CatchUp { .. }
        | Op::Answered { .. }
        | Op::Carried { .. }
        | Op::Settle { .. }
        | Op::Taken { .. }
        | Op::SetEnded { .. }
        | Op::Announced(_)
        | Op::Judge { .. }
        | Op::JudgeRefused { .. }
        | Op::Hear { .. }
        | Op::OriginTold { .. }
        | Op::CarryOn
        | Op::Bundle { .. }
        | Op::SendBundle { .. }
        | Op::AskForVotes { .. }
        | Op::NotAsked { .. }
        | Op::SettingsEdit { .. }
        | Op::FollowNetwork { .. }
        | Op::UnfollowNetwork { .. }
        | Op::BundleTaken { .. }
        | Op::AskToBeLet => false,
    }
}
