//! What a refusal says to an account that may not change another: which account may, and whether it
//! can be asked for its signature.
use ::program::{Error, Party, QueryCtx, not_found, unauthorized};
use identity_contract::nobody_signs_for;

use crate::AccountNumber;
use crate::rules::ACCOUNTS;

pub(crate) fn no_account(number: AccountNumber) -> Error {
    not_found(format!(
        "there is no account {number}: Named finds an account by its name"
    ))
}

pub(crate) fn not_its_steward(ctx: &QueryCtx, number: AccountNumber, steward: &Party) -> Error {
    match steward {
        Party::Program(_) => voted(
            ctx,
            format!("account {number} is changed by the validators' vote or by itself"),
        ),
        Party::Account(manager) if *manager == number => sent_by(
            ctx,
            number,
            format!("account {number} is changed by itself alone"),
        ),
        Party::Account(manager) => sent_by(
            ctx,
            *manager,
            format!("account {number} is changed by its manager, account {manager}, or by itself"),
        ),
    }
}

pub(crate) fn voted(ctx: &QueryCtx, why: String) -> Error {
    let asked = ctx.env().ask_to_vote(abi::role::IDENTITY);
    unauthorized(format!("{why}. {asked}"))
}

pub(crate) fn sent_by(ctx: &QueryCtx, signer: AccountNumber, why: String) -> Error {
    let held = match ACCOUNTS.get(ctx, &signer) {
        Ok(held) => held,
        Err(unread) => return unread,
    };
    let asked = held
        .and_then(|held| nobody_signs_for(signer, &held.kind()))
        .unwrap_or_else(|| {
            let signer = format!("account {signer}");
            ctx.env().ask_to_sign(&signer, "this op")
        });
    unauthorized(format!("{why}. {asked}"))
}
