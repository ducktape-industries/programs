//! What a refusal says of an item, and whom it sends the refused account to: the one account that may,
//! and the program where it can be asked for its signature, unless nobody signs for that account.
use ::program::{Error, ExecCtx, ProgramId, unauthorized};
use ownership_contract::signer::asked_to_sign;

use crate::{KEY_END, Party, Policy, Record, Writers, visible_text_of};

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
        "An AmendItem with add {actor}, which its owner sends, lets it write this item from then on"
    );
    let the_owners_own = policy.owner == *owner && !built_in;
    let ways_on = match the_owners_own {
        false => this_item,
        true => format!(
            "{this_item}, and Amend of policy {} every item of that policy",
            policy.id
        ),
    };
    let asked = asked_to_sign(ctx, owner, "this op")?;
    Err(unauthorized(format!(
        "{actor} may not write {}, a {kind} of {program}: it is {owner}'s, and its policy {} (#{}) {who_writes}. The item's key is {}. {ways_on}. {asked}",
        shown(key),
        policy.name,
        policy.id,
        as_sent(key),
    )))
}

// A key as an op or a query takes it: whoever copies one by hand loses a digit of its hex.
pub(crate) fn as_sent(key: &[u8]) -> String {
    let ends = match key.ends_with(KEY_END) {
        true => r"\u0000\u0000",
        false => "",
    };
    match visible_text_of(key) {
        Some(text) if !text.contains(['"', '\\']) => format!(r#"{{"utf8":"{text}{ends}"}}"#),
        _ => abi::hex(key),
    }
}

pub(crate) fn shown(key: &[u8]) -> String {
    match visible_text_of(key) {
        Some(text) => text.to_owned(),
        None => abi::hex(key),
    }
}
