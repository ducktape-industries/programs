//! Which of identity's ops count, so that an account with a guard (`identity_role::by_guard`) does them
//! signed by one alone.
use crate::{Change, Op};

/// Whether an op of identity's counts: it changes who acts as the person or as an agent of theirs, uses
/// what somebody entrusted to them, lets somebody or a computer into the network, or ends an agent for good.
pub fn counts(op: &Op) -> bool {
    match op {
        Op::AddGuard { .. }
        | Op::SetGuards { .. }
        | Op::AddKey { .. }
        | Op::AddKeyInvited { .. }
        | Op::RemoveKey { .. }
        | Op::SetManager { .. }
        | Op::SetScript {
            script: Some(_), ..
        }
        | Op::Entrust { .. }
        | Op::AgreeAhead { .. }
        | Op::AgreeAheadTo { .. }
        | Op::DoAgreed { .. }
        | Op::ActFor { .. }
        | Op::ActAs { .. }
        | Op::Invite { .. }
        | Op::InviteFor { .. }
        | Op::InviteNode { .. }
        | Op::Revoke { .. }
        | Op::RevokeMany { .. } => true,
        Op::SetAccount { changes, .. } | Op::MakeAgent { changes, .. } => {
            changes.iter().any(names_a_program)
        }
        Op::Create { .. }
        | Op::CreateInvited { .. }
        | Op::CreateAgent { .. }
        | Op::SetName { .. }
        | Op::SetProfile { .. }
        | Op::SetAvatar { .. }
        | Op::SetBio { .. }
        | Op::SetLook { .. }
        | Op::SetStatus { .. }
        | Op::Pause { .. }
        | Op::Suspend { .. }
        | Op::Resume { .. }
        | Op::SetOwnership { .. }
        | Op::AnswerParty { .. }
        | Op::NarrowTo { .. }
        | Op::SetScript { script: None, .. }
        | Op::AddReaderKey { .. }
        | Op::Block { .. }
        | Op::SetStandIns { .. }
        | Op::WithdrawInvite { .. }
        | Op::SetEphemeralKey { .. }
        | Op::AddEphemeralKey { .. }
        | Op::RemoveEphemeralKey { .. }
        | Op::TakeBack { .. }
        | Op::GiveBack { .. }
        | Op::AskMeAgain
        | Op::AskToJoin { .. }
        | Op::StopAsking { .. }
        | Op::AnswerAsking { .. }
        | Op::PublishDeviceEntry { .. }
        | Op::RetireDeviceEntry { .. }
        | Op::FoundDeviceGroup { .. }
        | Op::CommitDeviceGroup { .. }
        | Op::PublishDeviceKeyPackages { .. }
        | Op::SetAccountMlsKey { .. }
        | Op::ShareSecret { .. }
        | Op::PublishRecoveryKey { .. }
        | Op::SealToRecoveryKey { .. }
        | Op::Foreign { .. }
        | Op::ForeignCard { .. }
        | Op::Crossed { .. }
        | Op::Recrossed { .. }
        | Op::SetComputer { .. }
        | Op::NodeAccount { .. }
        | Op::NodeInvited { .. }
        | Op::ResourceAccount { .. }
        | Op::UseEntrusted { .. }
        | Op::CarryOn => false,
    }
}

/// A program that runs an account acts as it.
fn names_a_program(change: &Change) -> bool {
    matches!(change, Change::Script(Some(_)))
}
