//! Which of valset's ops count, so that an account with a guard (`identity_role::by_guard`) does them
//! only signed by one: its votes, and an ask, which casts what others entrusted to whoever asks.
use crate::{Motion, Op};

/// That a node runs a version (`UpgradeVouched`) is that node's own to say, by a key which is no guard.
pub fn counts(op: &Op) -> bool {
    match op {
        Op::Vote(motion) | Op::VoteSince { motion, .. } => {
            !matches!(motion, Motion::UpgradeVouched(_))
        }
        Op::Propose { .. } | Op::Ask { .. } | Op::AskFrom { .. } => true,
        Op::Enroll { .. }
        | Op::Leave
        | Op::SetHalo { .. }
        | Op::ClearHalo
        | Op::Declare { .. }
        | Op::WithdrawInvite { .. }
        | Op::Unvote(_)
        | Op::Carry { .. }
        | Op::Lapse
        | Op::Tell
        | Op::Decline(_)
        | Op::TellAsked { .. }
        | Op::CarryTogether(_)
        | Op::Begun
        | Op::ReplaceAsked { .. }
        | Op::CarryOn
        | Op::TellPassed { .. }
        | Op::TakenOut { .. }
        | Op::CastEntrusted { .. }
        | Op::CastRefused { .. }
        | Op::EpochOpened
        | Op::TellAskers { .. }
        | Op::TellEnded { .. }
        | Op::EndedTold { .. } => false,
    }
}
