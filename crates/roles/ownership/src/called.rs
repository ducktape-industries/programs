//! Parties as a refusal names them to a person: who they are, whom a change was to take out that it did
//! not find, and whose signature the refused asks for.
use identity_role::{AsksAccount as _, CallsAccount as _, name_and_number};
use program::{Error, QueryCtx};
use store::PageRequest;

use crate::{GroupId, Party, WhichGroup, WhichMembers, Writers, grouped};

const NAMED: usize = 8;

/// Why taking `missing` out of what `list` says changes nothing, with whom it does say.
pub fn takes_out_nobody(
    ctx: &QueryCtx,
    list: &str,
    write: &Writers,
    missing: &[Party],
) -> Result<String, Error> {
    let says = match write {
        Writers::Anyone => "it lets anyone write".to_owned(),
        Writers::Owner => "it lets its owner alone write".to_owned(),
        Writers::Listed(listed) => format!("it lists {}", called(ctx, listed)?),
    };
    let missing = called(ctx, missing)?;
    Ok(format!(
        "{list} does not list {missing}, so taking that out changes nothing: {says}"
    ))
}

/// Parties as a person reads them, the first few by name.
pub fn called(ctx: &QueryCtx, parties: &[Party]) -> Result<String, Error> {
    first_few(parties, |party| one_called(ctx, party))
}

pub fn one_called(ctx: &QueryCtx, party: &Party) -> Result<String, Error> {
    Ok(match party {
        Party::Account(number) => name_and_number(&ctx.called(*number)?, *number),
        other => other.to_string(),
    })
}

/// The first few parties, each as `call` says it, and how many more there are.
pub fn first_few(
    parties: &[Party],
    call: impl FnMut(&Party) -> Result<String, Error>,
) -> Result<String, Error> {
    let named = parties.iter().take(NAMED).map(call);
    let mut names = named.collect::<Result<Vec<_>, _>>()?;
    match parties.len() {
        0 => return Ok("nobody".to_owned()),
        all if all > NAMED => names.push(format!("{} more", all - NAMED)),
        _ => {}
    }
    Ok(names.join(", "))
}

/// What a refusal says to whoever needs a party's signature: whom to ask for it, or that nobody can be
/// asked and why.
pub fn asked_to_sign(ctx: &QueryCtx, party: &Party, what: &str) -> Result<String, Error> {
    let signer = match party {
        Party::Account(number) => {
            return ctx.ask_account_to_sign(*number, what);
        }
        Party::Group(_) => format!("an account of {party}"),
        Party::Vote => "the validators".to_owned(),
        Party::Program(program) => return Ok(format!("Only {program} itself sends {what}")),
    };
    Ok(ctx.env().ask_to_sign(&signer, what))
}

/// What any one member of a group may sign, asked of its members by number, since who reads the
/// refusal has to name a signer: the first few of them that somebody signs for.
pub fn asked_of_a_member(ctx: &QueryCtx, group: GroupId, what: &str) -> Result<String, Error> {
    let first = WhichMembers::All(PageRequest::first(NAMED as u64));
    let grouped = grouped(ctx, WhichGroup::Number(group), first)?;
    let members = grouped.map(|grouped| grouped.members.items);
    let mut signers = Vec::new();
    for member in members.unwrap_or_default() {
        if ctx.why_nobody_signs(member)?.is_none() {
            signers.push(member);
        }
    }
    match signers.as_slice() {
        [] => {
            let member = format!("a member of group {group}");
            Ok(ctx.env().ask_to_sign(&member, what))
        }
        [only] => ctx.ask_account_to_sign(*only, what),
        several => {
            let listed: Vec<String> = several.iter().map(u64::to_string).collect();
            let one_of = format!("one of the accounts {}", listed.join(", "));
            Ok(ctx.env().ask_to_sign(&one_of, what))
        }
    }
}
