//! Which of secrets' ops count, so that an account with a guard (`identity_role::by_guard`) does them only
//! signed by one: letting somebody read a secret, which nothing takes back once they opened it.
use crate::Op;

pub fn counts(op: &Op) -> bool {
    match op {
        Op::Offer { .. } => true,
        Op::Create { .. }
        | Op::SetAccess { .. }
        | Op::Relabel { .. }
        | Op::Remove { .. }
        | Op::Withdraw { .. }
        | Op::Store { .. }
        | Op::Held { .. }
        | Op::Dropped { .. }
        | Op::Ask { .. }
        | Op::Approve { .. }
        | Op::Decline { .. }
        | Op::Answer { .. }
        | Op::Close { .. }
        | Op::Register
        | Op::Unplaced { .. }
        | Op::HeldValues { .. }
        | Op::LostValues { .. }
        | Op::UntakenValues { .. }
        | Op::Unanswerable { .. }
        | Op::Deleted { .. }
        | Op::CarryOn
        | Op::Follow { .. }
        | Op::Lost { .. }
        | Op::SetKey { .. }
        | Op::Put { .. }
        | Op::Hand { .. }
        | Op::Moved { .. }
        | Op::Announced(_)
        | Op::TellOwners { .. } => false,
    }
}
