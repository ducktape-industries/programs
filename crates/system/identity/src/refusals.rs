//! What a refusal says to an account that may not change another: which account may, and whether it
//! can be asked for its signature.
use ::program::{Error, Party, QueryCtx, not_found, unauthorized};
use identity_contract::{name_and_number, nobody_signs_for};

use crate::AccountNumber;
use crate::rules::ACCOUNTS;

pub(crate) fn no_account(number: AccountNumber) -> Error {
    not_found(format!(
        "there is no account {number}: Named finds an account by its name"
    ))
}

pub(crate) fn called(ctx: &QueryCtx, number: AccountNumber) -> Result<String, Error> {
    let held = ACCOUNTS.get(ctx, &number)?;
    let name = held.map(|held| crate::finding::called(ctx, &held));
    Ok(name_and_number(
        &name.transpose()?.unwrap_or_default(),
        number,
    ))
}

pub(crate) fn not_its_steward(ctx: &QueryCtx, number: AccountNumber, steward: &Party) -> Error {
    let named = match called(ctx, number) {
        Ok(named) => named,
        Err(unread) => return unread,
    };
    match steward {
        Party::Program(_) => voted(
            ctx,
            format!("{named} is changed by the validators' vote or by itself"),
        ),
        Party::Account(manager) if *manager == number => {
            sent_by(ctx, number, format!("{named} is changed by itself alone"))
        }
        Party::Account(manager) => sent_by(
            ctx,
            *manager,
            format!("{named} is changed by its manager, account {manager}, or by itself"),
        ),
    }
}

pub(crate) fn voted(ctx: &QueryCtx, why: String) -> Error {
    let asked = ctx.env().ask_to_vote(abi::role::IDENTITY);
    unauthorized(format!("{why}. {asked}"))
}

pub(crate) fn sent_by(ctx: &QueryCtx, signer: AccountNumber, why: String) -> Error {
    match how_to_ask(ctx, signer) {
        Ok(asked) => unauthorized(format!("{why}. {asked}")),
        Err(unread) => unread,
    }
}

/// How whoever was refused gets the signature of `signer`, or that nobody signs for that account.
pub(crate) fn how_to_ask(ctx: &QueryCtx, signer: AccountNumber) -> Result<String, Error> {
    let held = ACCOUNTS.get(ctx, &signer)?;
    let nobody = held
        .as_ref()
        .and_then(|held| nobody_signs_for(signer, &held.kind()));
    Ok(nobody.unwrap_or_else(|| {
        let name = held.map(|held| held.card.name).unwrap_or_default();
        let signer = name_and_number(&name, signer);
        ctx.env().ask_to_sign(&signer, "this op")
    }))
}
