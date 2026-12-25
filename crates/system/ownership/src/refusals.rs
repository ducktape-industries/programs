//! What a refusal says of an item, and whom it sends the refused account to: the one account that may,
//! and the program where it can be asked for its signature, unless nobody signs for that account.
use ::program::{Error, ExecCtx, ProgramId, unauthorized};
use ownership_contract::signer::asked_to_sign;

use crate::{Party, Policy, Record, Writers, visible_text_of};

pub(crate) fn refuse_write(
    ctx: &ExecCtx,
    actor: &Party,
    (program, key): &(ProgramId, Vec<u8>),
    record: &Record,
    policy: &Policy,
    built_in: bool,
) -> Result<(), Error> {
    let owner = &record.owner;
    let kind = record.kind.as_deref().unwrap_or("key");
    let lets_the_owner_alone = matches!(policy.write, Writers::Owner);
    let who_writes = match lets_the_owner_alone {
        true => "lets its owner alone write it".to_owned(),
        false => format!("does not list {actor}"),
    };
    let this_item = format!(
        "this op, or an AmendItem with add {actor}, which lets it write this item from then on"
    );
    let the_owners_own = policy.owner == *owner && !built_in;
    let ways_on = match the_owners_own {
        false => this_item,
        true => format!(
            "{this_item} (Amend policy {} lets it write every item of that policy)",
            policy.id
        ),
    };
    let asked = asked_to_sign(ctx, owner, &ways_on)?;
    Err(unauthorized(format!(
        "{actor} may not write {}, a {kind} of {program}: it is {owner}'s, and its policy {} (#{}) {who_writes}. {asked}. The item's key is {}",
        shown(key),
        policy.name,
        policy.id,
        abi::hex(key),
    )))
}

pub(crate) fn shown(key: &[u8]) -> String {
    match visible_text_of(key) {
        Some(text) => text.to_owned(),
        None => abi::hex(key),
    }
}
