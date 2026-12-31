//! Which of halo's ops count, so that an account with a guard (`identity_role::by_guard`) does them only
//! signed by one: those that put a program on a computer, let it do more there or let somebody in.
use crate::{Op, Terms};

/// What takes any of that back never does, and nor does what the vote, a program or a node says.
pub fn counts(op: &Op) -> bool {
    match op {
        Op::PlaceWithin { .. }
        | Op::Place { .. }
        | Op::PlaceOn { .. }
        | Op::PlaceFor { .. }
        | Op::ApproveCommand { .. }
        | Op::ApproveCommandThatReaches { .. }
        | Op::OpenMachine { open: true, .. }
        | Op::Attach { attached: true, .. } => true,
        Op::AllowProgram { add, .. } => !add.is_empty(),
        Op::LendTo { add, .. } => !add.is_empty(),
        Op::ChangeTerms { add_callers, .. } => !add_callers.is_empty(),
        Op::ChangeLogReaders { add, .. } => !add.is_empty(),
        Op::AnswerLogAsk { lets, .. } => lets.is_some(),
        Op::Terms { terms, .. } => lets_somebody_in(terms.as_ref()),
        Op::Open { .. }
        | Op::Set { .. }
        | Op::Close { .. }
        | Op::Register { .. }
        | Op::RegisterInvited { .. }
        | Op::Leave
        | Op::Unplace { .. }
        | Op::Claim { .. }
        | Op::OpenMachine { open: false, .. }
        | Op::SendWork { .. }
        | Op::Optional { .. }
        | Op::ChangeOptional { .. }
        | Op::Grants { .. }
        | Op::ChangeGrants { .. }
        | Op::Permit { .. }
        | Op::Allow { .. }
        | Op::ChangeAllowed { .. }
        | Op::Attach {
            attached: false, ..
        }
        | Op::PlacersOf { .. }
        | Op::ForOwners { .. }
        | Op::TakeBack { .. }
        | Op::TakeBackCommand { .. }
        | Op::Unlist { .. }
        | Op::TakeOut { .. }
        | Op::Beside { .. }
        | Op::Coordinators { .. }
        | Op::ChangeCoordinators { .. }
        | Op::OpenByLink { .. }
        | Op::Hears { .. }
        | Op::Lacks { .. }
        | Op::LimitUse { .. }
        | Op::Lends { .. }
        | Op::CarryOn
        | Op::Follow { .. }
        | Op::StartAgain { .. }
        | Op::ReadLog { .. }
        | Op::LogRead { .. } => false,
    }
}

/// Terms that name no callers let everyone in.
fn lets_somebody_in(terms: Option<&Terms>) -> bool {
    let callers = terms.and_then(|terms| terms.callers.as_ref());
    callers.is_none_or(|named| !named.is_empty())
}
