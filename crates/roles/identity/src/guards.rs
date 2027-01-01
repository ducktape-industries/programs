//! Guards: the keys of an account that sign only once its person was checked, by a face, a fingerprint, a
//! device's passcode, a passkey or words on paper. While an account has one, an op that counts goes through signed by one alone.
//! Each program says which of its own ops count, refuses by [`by_guard`], and tells the app the same in
//! its warning module.
use abi::{AccountNumber, Scheme};
use program::{Error, Origin, Principal, QueryCtx, code, unauthorized};
use store::PageRequest;

use crate::{AsksAccount as _, Key, ask};

const NAMED_IN_A_REFUSAL: usize = 3;

/// What the app calls the key of an account that its recovery words are.
pub const RECOVERY_KEY_LABEL: &str = "Recovery key";
/// What the app calls a passkey of an account.
pub const PASSKEY_LABEL: &str = "Passkey";

/// Whether a key is a passkey, which no one device holds. The chip of an older phone or Mac signs under the same
/// scheme, by a key that is that device's own and goes by its name.
pub fn is_a_passkey(scheme: Scheme, label: Option<&str>) -> bool {
    scheme == Scheme::Secp256r1 && label == Some(PASSKEY_LABEL)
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
    let guards = guards_of(ctx, account)?;
    if goes_through(&guards, key) {
        return Ok(());
    }
    let ask = ctx.ask_account_to_sign(account, "this op")?;
    let labels = guards.into_iter().map(|guard| guard.label);
    Err(unguarded(labels, &ask))
}

/// Whether what counts goes through for `account` signed by `key`: a guard of it, or it has none.
pub fn may_count(ctx: &QueryCtx, account: AccountNumber, key: &[u8]) -> Result<bool, Error> {
    Ok(goes_through(&guards_of(ctx, account)?, key))
}

fn goes_through(guards: &[Key], key: &[u8]) -> bool {
    guards.is_empty() || guards.iter().any(|guard| guard.key == key)
}

/// The guards of an account: none where whoever fills the role keeps none (the feature `guards`).
fn guards_of(ctx: &QueryCtx, account: AccountNumber) -> Result<Vec<Key>, Error> {
    let page = PageRequest::every();
    match ctx.ask_role(ask::Guards { account, page }) {
        Err(refused) if refused.code == code::UNSUPPORTED => Ok(Vec::new()),
        told => Ok(told?.items),
    }
}

/// The refusal of an op that counts, from an account whose guards go by `labels`.
pub fn unguarded(labels: impl Iterator<Item = Option<String>>, ask: &str) -> Error {
    let named: Vec<String> = labels.take(NAMED_IN_A_REFUSAL).flatten().collect();
    let there = match named.is_empty() {
        true => "on a device of yours that asks for it".to_owned(),
        false => format!("with one of these: {}", named.join(", ")),
    };
    unauthorized(format!(
        "your account does this only once it was checked that it's you, and this was signed without that. Do it in the app {there}. {ask}"
    ))
}
