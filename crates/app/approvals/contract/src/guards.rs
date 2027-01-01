//! Which of approvals' ops count, so that an account with a guard (`identity_role::by_guard`) does them
//! only signed by one: those that record its yes. A no counts nowhere, and asking is no yes.
use crate::Op;

pub fn counts(op: &Op) -> bool {
    match op {
        Op::Ran { .. } | Op::RanAs { .. } => true,
        Op::Ask { .. }
        | Op::AskDecision { .. }
        | Op::AnswerDecision { .. }
        | Op::AnsweredAt { .. }
        | Op::TellEarlier { .. }
        | Op::Decline { .. }
        | Op::Withdraw { .. }
        | Op::Settle { .. }
        | Op::WithdrawChoice { .. }
        | Op::Decided { .. }
        | Op::CarryOn
        | Op::AskFrom { .. }
        | Op::Voted { .. }
        | Op::PassOn { .. } => false,
    }
}
