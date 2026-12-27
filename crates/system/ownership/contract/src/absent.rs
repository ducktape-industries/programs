//! Whom a change was to take out that it did not find: what its answer says, and what whoever may not
//! make it is told before anybody is asked to sign a change that takes out nobody.
use crate::{Party, Writers};
use ::program::{AccountNumber, Error, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::{CallsAccount as _, name_and_number};

const NAMED: usize = 8;

/// What a change of who may write answers.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Amended {
    pub not_listed: Vec<Party>,
}

/// What a change of a group's members answers.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct MembersSet {
    pub not_members: Vec<AccountNumber>,
}

impl Writers {
    /// Those of `parties` these writers do not list.
    pub fn missing(&self, parties: &[Party]) -> Vec<Party> {
        let listed = match self {
            Writers::Listed(listed) => listed.as_slice(),
            Writers::Anyone | Writers::Owner => &[],
        };
        let missing = parties.iter().filter(|party| !listed.contains(party));
        missing.cloned().collect()
    }
}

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
