//! Which of ownership's ops count, so that an account with a guard (`identity_role::by_guard`) does them
//! only signed by one: handing something to somebody else, and saying who is in a group or manages it.
use crate::Op;

/// Who else may write what stays the owner's counts nowhere: the owner takes it back as they gave it.
pub fn counts(op: &Op) -> bool {
    match op {
        Op::Transfer { .. }
        | Op::SetMembers { .. }
        | Op::EditGroup { .. }
        | Op::AmendGroup {
            manager: Some(_), ..
        } => true,
        Op::Create { .. }
        | Op::Edit { .. }
        | Op::Retire { .. }
        | Op::Switch { .. }
        | Op::Relink { .. }
        | Op::SetDefault { .. }
        | Op::Adopt { .. }
        | Op::Moved { .. }
        | Op::CreateGroup { .. }
        | Op::CreateFor { .. }
        | Op::Offer { .. }
        | Op::Withdraw { .. }
        | Op::Take { .. }
        | Op::Watch { .. }
        | Op::NameOwners { .. }
        | Op::CarryOn
        | Op::Amend { .. }
        | Op::Regrant { .. }
        | Op::AmendGroup { manager: None, .. }
        | Op::AmendItem { .. }
        | Op::SetItem { .. }
        | Op::LetWrite { .. }
        | Op::Record { .. } => false,
    }
}
