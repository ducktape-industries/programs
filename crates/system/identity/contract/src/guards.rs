//! Guards: the keys of an account that sign only once its person was checked, by a face, a fingerprint, a
//! passkey or words on paper. While an account has one, an op that counts goes through signed by one alone.
//! Each program says which of its own ops count (as [`counts`] here), refuses by [`by_guard`], and tells
//! the app the same in its warning module.
use program::{Error, Origin, Principal, QueryCtx, unauthorized, unexpected_reply};
use store::PageRequest;

use crate::{AccountNumber, AsksAccount as _, Op, Query, Reply, Scheme};

const NAMED_IN_A_REFUSAL: u64 = 3;

/// What the app calls the key of an account that its recovery words are.
pub const RECOVERY_KEY_LABEL: &str = "Recovery key";
/// What the app calls a passkey of an account.
pub const PASSKEY_LABEL: &str = "Passkey";

/// Whether a key is a passkey, which no one device holds. The chip of an older phone or Mac signs under the same
/// scheme, by a key that is that device's own and goes by its name.
pub fn is_a_passkey(scheme: Scheme, label: Option<&str>) -> bool {
    scheme == Scheme::Secp256r1 && label == Some(PASSKEY_LABEL)
}

/// Whether an op of identity's counts: it changes who acts as the person or as an agent of theirs, or
/// uses what somebody entrusted to them.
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
        | Op::ActFor { .. } => true,
        Op::Create { .. }
        | Op::CreateInvited { .. }
        | Op::CreateAgent { .. }
        | Op::SetName { .. }
        | Op::SetProfile { .. }
        | Op::SetAvatar { .. }
        | Op::SetBio { .. }
        | Op::SetLook { .. }
        | Op::SetStatus { .. }
        | Op::Suspend { .. }
        | Op::Resume { .. }
        | Op::SetOwnership { .. }
        | Op::AnswerParty { .. }
        | Op::NarrowTo { .. }
        | Op::SetScript { script: None, .. }
        | Op::Revoke { .. }
        | Op::RevokeMany { .. }
        | Op::AddReaderKey { .. }
        | Op::Block { .. }
        | Op::SetStandIns { .. }
        | Op::Invite { .. }
        | Op::InviteNode { .. }
        | Op::WithdrawInvite { .. }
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
        | Op::NodeAccount { .. }
        | Op::NodeInvited { .. }
        | Op::ResourceAccount { .. }
        | Op::UseEntrusted { .. }
        | Op::DoAgreed { .. }
        | Op::CarryOn => false,
    }
}

/// Refuses an op that counts where its account has a guard and signed this frame with another key. What
/// no key of the account signed passes: a program's own message, and what identity sends as somebody,
/// since whoever had that sent signed for it there.
pub fn by_guard(ctx: &QueryCtx) -> Result<(), Error> {
    match signed_by(ctx) {
        Some((account, key)) => guarded(ctx, account, &key),
        None => Ok(()),
    }
}

/// As [`by_guard`], for an op that doesn't count itself and gives rise to one that would.
pub fn is_by_guard(ctx: &QueryCtx) -> Result<bool, Error> {
    match signed_by(ctx) {
        Some((account, key)) => may_count(ctx, account, &key),
        None => Ok(true),
    }
}

fn signed_by(ctx: &QueryCtx) -> Option<(AccountNumber, Vec<u8>)> {
    let env = ctx.env();
    match (&env.origin, &env.sender) {
        (Origin::Signed(key), Some(Principal::Account(account))) if !key.is_empty() => {
            Some((*account, key.clone()))
        }
        _ => None,
    }
}

/// Refuses what counts for `account` where it has a guard and `key`, whose word this is, is none: a
/// guard signs for its own account, and nothing else speaks for that account in its place.
pub fn guarded(ctx: &QueryCtx, account: AccountNumber, key: &[u8]) -> Result<(), Error> {
    match may_count(ctx, account, key)? {
        true => Ok(()),
        false => Err(wants_a_guard(ctx, account)?),
    }
}

/// Whether what counts goes through for `account` signed by `key`: a guard of it, or it has none.
pub fn may_count(ctx: &QueryCtx, account: AccountNumber, key: &[u8]) -> Result<bool, Error> {
    let asked = Query::MayCount {
        account,
        key: key.to_vec(),
    };
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    match ctx.query::<Query, Reply>(&identity, &asked)? {
        Reply::MayCount(may) => Ok(may),
        other => Err(unexpected_reply(&identity, "MayCount", &other)),
    }
}

/// What somebody reads whose op counts and was signed by another key than a guard of `account`.
fn wants_a_guard(ctx: &QueryCtx, account: AccountNumber) -> Result<Error, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = Query::Guards {
        account,
        page: PageRequest::first(NAMED_IN_A_REFUSAL),
    };
    let guards = match ctx.query::<Query, Reply>(&identity, &asked)? {
        Reply::Guards(page) => page.items,
        other => return Err(unexpected_reply(&identity, "Guards", &other)),
    };
    let ask = ctx.ask_account_to_sign(account, "this op")?;
    Ok(unguarded(guards.into_iter().map(|guard| guard.label), &ask))
}

/// The refusal of an op that counts, from an account whose guards go by `labels`.
pub fn unguarded(labels: impl Iterator<Item = Option<String>>, ask: &str) -> Error {
    let named: Vec<String> = labels.flatten().collect();
    let there = match named.is_empty() {
        true => "on a device of yours that asks for it".to_owned(),
        false => format!("with one of these: {}", named.join(", ")),
    };
    unauthorized(format!(
        "your account does this only with your face, fingerprint or passkey, and this was signed without it. Do it in the app {there}. {ask}"
    ))
}
