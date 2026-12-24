//! Whether an actor may write or delete a key: one rule over the lists access keeps and the owners
//! the key's program answers. access judges every program's keys by it, and a program its own, whose
//! owners it knows itself: while it answers a query, nobody on that stack may ask it for them.
use ::program::{AccountNumber, Error, ProgramId, QueryCtx, unexpected_reply};

use crate::{Action, Need, Ownership, Party, Query, Reply, Resource, Writers, ancestors, writers};

pub fn judge<E>(
    program: &str,
    actor: &[Party],
    need: &Need,
    list: impl FnMut(&str) -> Result<Option<Ownership>, E>,
    mut resource: impl FnMut(&str) -> Result<Resource, E>,
) -> Result<Option<String>, E> {
    let writers = writers(&need.key, list, &mut resource)?;
    if writers.allows(actor) {
        return Ok(None);
    }
    let deletes_as_an_owner_above =
        need.action == Action::Delete && owns_above(&need.key, actor, resource)?;
    if deletes_as_an_owner_above {
        return Ok(None);
    }
    Ok(Some(format!(
        "{} may not {} {} in {program}: {}",
        who(actor),
        verb(need.action),
        need.key,
        allowed(&writers)
    )))
}

pub fn judge_own(
    ctx: &QueryCtx,
    account: AccountNumber,
    key: String,
    resource: impl FnMut(&str) -> Result<Resource, Error>,
) -> Result<Option<String>, Error> {
    let env = ctx.env();
    let Some(access) = env.roles.get(abi::role::ACCESS) else {
        return Ok(None);
    };
    let actor = [Party::Account(account)];
    let list = |at: &str| list_on(ctx, access, &env.program, at);
    judge(&env.program, &actor, &Need::write(key), list, resource)
}

pub fn list_on(
    ctx: &QueryCtx,
    access: &ProgramId,
    program: &str,
    key: &str,
) -> Result<Option<Ownership>, Error> {
    let asked = Query::List {
        program: program.to_owned(),
        key: key.to_owned(),
    };
    match ctx.query::<Query, Reply>(access, &asked)? {
        Reply::List(list) => Ok(list),
        other => Err(unexpected_reply(access, "List", &other)),
    }
}

fn owns_above<E>(
    key: &str,
    actor: &[Party],
    mut resource: impl FnMut(&str) -> Result<Resource, E>,
) -> Result<bool, E> {
    for at in ancestors(key).skip(1) {
        let owner = resource(at)?.owner;
        let owns = owner.is_some_and(|owner| actor.contains(&owner));
        if owns {
            return Ok(true);
        }
    }
    Ok(false)
}

fn verb(action: Action) -> &'static str {
    match action {
        Action::Write => "write",
        Action::Delete => "delete",
    }
}

fn who(actor: &[Party]) -> String {
    match actor {
        [] => "no one".into(),
        parties => parties
            .iter()
            .map(party)
            .collect::<Vec<_>>()
            .join(", sent by "),
    }
}

fn party(party: &Party) -> String {
    match party {
        Party::Account(number) => format!("account {number}"),
        Party::Program(program) => format!("program {program}"),
    }
}

fn allowed(writers: &Writers) -> String {
    let Writers::Listed { at, owner, list } = writers else {
        return "anyone may".into();
    };
    let owner = owner.as_ref().map(party);
    let listed = list
        .listed()
        .iter()
        .map(party)
        .collect::<Vec<_>>()
        .join(", ");
    let allows = match (list, owner) {
        (Ownership::Anyone, _) => "anyone".to_owned(),
        (Ownership::Owner, Some(owner)) => format!("only its owner, {owner}"),
        (Ownership::Owner, None) => "no one: it has no owner".to_owned(),
        (Ownership::Listed(_), Some(owner)) => format!("its owner, {owner}, and {listed}"),
        (Ownership::Listed(_), None) => listed,
    };
    format!("the list on {at} allows {allows}")
}
