//! The links of a policy (`policy/<id>`) and of a group (`group/<id>`), as an op's description names one
//! and as `LinkPreviews` reads one. A policy reads as who may write by it, which is what whoever signs an
//! op that names one agrees to, and then by its name, which is its owner's own word for it.
use ::program::{Error, QueryCtx};
use ownership_contract::absent::first_few;

use crate::rules::{effective, group_of, policy_of};
use crate::{GroupId, PROGRAM, Party, PolicyId, Writers};

const POLICY: &str = "policy";
const GROUP: &str = "group";

pub(crate) fn policy(id: PolicyId) -> describe::Value {
    item(POLICY, id, format!("#{id}"))
}

pub(crate) fn group(id: GroupId) -> describe::Value {
    item(GROUP, id, Party::Group(id).to_string())
}

fn item(kind: &str, id: u64, said: String) -> describe::Value {
    describe::Value::Item {
        program: PROGRAM.to_owned(),
        path: vec![kind.to_owned(), id.to_string()],
        said,
    }
}

pub(crate) fn label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    let [kind, id] = path else {
        return Ok(None);
    };
    let Ok(id) = id.parse() else {
        return Ok(None);
    };
    match kind.as_str() {
        POLICY => policy_label(ctx, id),
        GROUP => group_label(ctx, id),
        _ => Ok(None),
    }
}

fn policy_label(ctx: &QueryCtx, id: PolicyId) -> Result<Option<String>, Error> {
    let Some(named) = policy_of(ctx, id)? else {
        return Ok(None);
    };
    let governs = effective(ctx, id)?;
    let owner = std::slice::from_ref(&governs.owner);
    let who = match &governs.write {
        Writers::Anyone => "anyone".to_owned(),
        Writers::Owner => format!("only {}", called(ctx, owner)?),
        Writers::Listed(parties) => called(ctx, &[owner, parties.as_slice()].concat())?,
    };
    Ok(Some(format!("{who} may write · {} (#{id})", named.name)))
}

pub(crate) fn group_label(ctx: &QueryCtx, id: GroupId) -> Result<Option<String>, Error> {
    let numbered = Party::Group(id).to_string();
    let named = group_of(ctx, id)?.map(|group| group.name);
    Ok(named.map(|name| format!("{name} ({numbered})")))
}

/// The validators' vote, as a person reads it among who may do something.
pub(crate) const BY_THE_VOTE: &str = "whoever approves changes here";

fn called(ctx: &QueryCtx, parties: &[Party]) -> Result<String, Error> {
    first_few(parties, |party| {
        let group = match party {
            Party::Group(id) => group_label(ctx, *id)?,
            Party::Vote => Some(BY_THE_VOTE.to_owned()),
            Party::Account(_) | Party::Program(_) => None,
        };
        match group {
            Some(named) => Ok(named),
            None => ownership_contract::absent::one_called(ctx, party),
        }
    })
}
