//! What a refusal says of an item, and whom it sends the refused account to: the one account that may,
//! and the program where it can be asked for its signature, unless nobody signs for that account.
use ::program::{Error, ExecCtx, ProgramId, WHOEVER_ASKED, not_found, unauthorized};
use ownership_contract::absent::called;
use ownership_contract::signer::asked_to_sign;

use crate::{Group, KEY_END, Op, Party, Policy, PolicyId, Record, Writers, visible_text_of};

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

/// What a default takes, to `me`, who named policy `id`: its owner's signature on the same op would
/// set the owner's own default. A number that is a team's gets the policy that lists the team, for
/// whoever's default it is to be to sign.
pub(crate) fn no_default(
    ctx: &ExecCtx,
    id: PolicyId,
    found: Option<Policy>,
    group: Option<Group>,
    me: &Party,
) -> Result<Error, Error> {
    let whose = match &found {
        Some(policy) => {
            let owner = called(ctx, std::slice::from_ref(&policy.owner))?;
            format!("policy {} (#{id}) belongs to {owner}", policy.name)
        }
        None => format!("there is no policy #{id}"),
    };
    let own = called(ctx, std::slice::from_ref(me))?;
    let team = [Party::Group(id)];
    let is_a_teams = |policy: &Policy| !policy.write.missing(&team).is_empty();
    let way_on = match group.filter(|_| found.as_ref().is_none_or(is_a_teams)) {
        Some(Group { name, .. }) => {
            let create = Op::Create {
                name: name.clone(),
                write: Writers::Listed(team.to_vec()),
            };
            let ops = [abi::encode(&create)];
            let asked = ctx.env().ask_to_sign_instead(WHOEVER_ASKED, &ops);
            format!(
                "Group #{id} ({name}) is a team, not a policy: first Create makes a policy that lists it, then this op takes that policy's number, which Policies shows. Whoever is to make the things sends both. {asked}"
            )
        }
        None if found.is_some() => {
            let asked = ctx.env().ask_to_sign(WHOEVER_ASKED, "this op");
            format!("Create makes one. Where that policy is theirs, they send this op. {asked}")
        }
        None => "Create makes one".to_owned(),
    };
    let said = format!(
        "{whose}. A default is a policy of whoever sends this op, for what they make from then on: Policies lists those of {own}. {way_on}"
    );
    Ok(match found {
        Some(_) => unauthorized(said),
        None => not_found(said),
    })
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
