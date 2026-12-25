//! What a refusal says to whoever needs a party's signature: whom to ask for it, or that nobody can
//! be asked and why.
use crate::{GroupId, PageRequest, Party, Query, Reply};
use ::program::{Error, QueryCtx, unexpected_reply};
use identity_contract::AsksAccount as _;

const NAMED: u64 = 8;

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
    let guardian = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let page = PageRequest::first(NAMED);
    let members = match ctx.query::<Query, Reply>(&guardian, &Query::Members { group, page })? {
        Reply::Members(page) => page.items,
        other => return Err(unexpected_reply(&guardian, "Members", &other)),
    };
    let mut signers = Vec::new();
    for member in members {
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
