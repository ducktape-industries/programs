//! The rules: a key's writers are the nearest list at or above it, else the default its owner
//! declares, else anyone. The key's owner or the program that names it sets a list, an owner above
//! may delete it, and a delete drops every list at and below its key.

use ::program::{
    Action, Error, ExecCtx, Need, Origin, Ownership, Party, ProgramId, QueryCtx, Range, Resource,
    access_checker, not_found, unauthorized, unexpected_reply, wrong_state,
};
use access_contract::{Writers, judge, writers};
use store::{KeyCodec, Map, PageRequest, PageResponse, Renamed};

use crate::Listed;

pub(crate) const LISTS: Map<(ProgramId, String), Ownership> = Map::new("l/");
pub(crate) const NAMES: Renamed = Renamed::new("program-name/");

// Where this program does not fill the access role no write goes by its lists, so to set one or to
// answer who may write by them would tell the asker something untrue.
pub(crate) fn in_force(ctx: &QueryCtx, program: &ProgramId, key: &str) -> Result<(), Error> {
    let env = ctx.env();
    let filled_by = access_checker(&env.roles);
    if filled_by == Some(&env.program) {
        return Ok(());
    }
    let filled_by = filled_by.map_or("no program", String::as_str);
    let guardian = env.role(abi::role::OWNERSHIP)?;
    let instead = match recorded(ctx, guardian, program, key)? {
        true => format!(
            "Who may write {key} of {program} is {guardian}'s to say: ask {guardian} Effective, and the item's owner changes it with {guardian} AmendItem or Relink"
        ),
        false => format!(
            "{guardian} holds no item of {program} at the key {key}: {program}'s own queries answer the key of one it keeps, and an op of its own says who may do anything else in it (network_schema with program {program})"
        ),
    };
    Err(wrong_state(format!(
        "{} decides nothing on this network ({filled_by} fills the access role), so a list set here lets nobody in and keeps nobody out. {instead}",
        env.program
    )))
}

fn recorded(
    ctx: &QueryCtx,
    guardian: &ProgramId,
    program: &ProgramId,
    key: &str,
) -> Result<bool, Error> {
    let asked = ownership_contract::Query::Record {
        program: program.clone(),
        key: key.as_bytes().to_vec(),
    };
    match ctx.query::<ownership_contract::Query, ownership_contract::Reply>(guardian, &asked)? {
        ownership_contract::Reply::Record(record) => Ok(record.is_some()),
        other => Err(unexpected_reply(guardian, "Record", &other)),
    }
}

pub(crate) fn check(
    ctx: &ExecCtx,
    program: ProgramId,
    actor: Vec<Party>,
    needs: Vec<Need>,
) -> Result<(), Error> {
    ctx.env().kernel()?;
    if let Some(refusal) = judged(ctx, &program, &actor, &needs)? {
        return Err(unauthorized(refusal));
    }
    let deleted = needs.iter().filter(|need| need.action == Action::Delete);
    for need in deleted {
        drop_below(ctx, &program, &need.key)?;
    }
    Ok(())
}

pub(crate) fn judged(
    ctx: &QueryCtx,
    program: &ProgramId,
    actor: &[Party],
    needs: &[Need],
) -> Result<Option<String>, Error> {
    for need in needs {
        let refusal = judge(
            program,
            actor,
            need,
            |at| list(ctx, program, at),
            |at| resource_of(ctx, program, at),
        )?;
        if refusal.is_some() {
            return Ok(refusal);
        }
    }
    Ok(None)
}

fn drop_below(ctx: &ExecCtx, program: &ProgramId, key: &str) -> Result<(), Error> {
    for (held, _) in at_and_below(ctx, program, key)? {
        LISTS.remove(ctx, &held);
    }
    Ok(())
}

type Row = ((ProgramId, String), Ownership);

fn at_and_below(ctx: &QueryCtx, program: &ProgramId, key: &str) -> Result<Vec<Row>, Error> {
    let row = (NAMES.stored(ctx, program)?, key.to_owned());
    let mut below = LISTS.key(&row.0);
    let at = LISTS.get(ctx, &row)?.map(|list| (row, list));
    let mut nested = Vec::new();
    format!("{key}/").encode_key(&mut nested);
    nested.truncate(nested.len().saturating_sub(2));
    below.extend_from_slice(&nested);
    let nested = LISTS.scan(ctx, Range::prefix(below))?;
    Ok(at.into_iter().chain(nested).collect())
}

pub(crate) fn moved(ctx: &ExecCtx, program: ProgramId, from: &str, to: &str) -> Result<(), Error> {
    let by_program = ctx.env().origin == Origin::Program(program.clone());
    if !by_program {
        return Err(unauthorized(format!(
            "only {program} moves the lists of its keys"
        )));
    }
    let rows = at_and_below(ctx, &program, from)?;
    for (held, list) in rows {
        LISTS.remove(ctx, &held);
        let (kept_under, key) = held;
        let rest = &key[from.len()..];
        LISTS.put(ctx, &(kept_under, format!("{to}{rest}")), &list);
    }
    Ok(())
}

pub(crate) fn set(
    ctx: &ExecCtx,
    program: ProgramId,
    key: String,
    list: Option<Ownership>,
) -> Result<(), Error> {
    let owner = owner_setting(ctx, &program, &key)?;
    let Some(list) = list else {
        LISTS.remove(ctx, &(NAMES.stored(ctx, &program)?, key));
        return Ok(());
    };
    let list = list.settled(owner.as_ref());
    known(ctx, &list)?;
    put(ctx, &program, key, &list)
}

pub(crate) fn amend(
    ctx: &ExecCtx,
    program: ProgramId,
    key: String,
    add: &Ownership,
    remove: &Ownership,
) -> Result<(), Error> {
    let owner = owner_setting(ctx, &program, &key)?;
    let list = match writers_of(ctx, &program, &key)? {
        Writers::Anyone => Ownership::Anyone,
        Writers::Listed { list, .. } => list,
    };
    if list == Ownership::Anyone {
        return Ok(());
    }
    let list = list.settled(owner.as_ref());
    let stay = (list.listed().iter()).filter(|party| !remove.listed().contains(party));
    let amended = Ownership::Listed(stay.chain(add.listed()).cloned().collect());
    let amended = amended.settled(owner.as_ref());
    if amended == list {
        return Ok(());
    }
    known(ctx, add)?;
    put(ctx, &program, key, &amended)
}

fn put(ctx: &ExecCtx, program: &ProgramId, key: String, list: &Ownership) -> Result<(), Error> {
    LISTS.put(ctx, &(NAMES.stored(ctx, program)?, key), list);
    Ok(())
}

// Whose key it is, for a sender that may set its list: its owner, or the program for a key of its
// own, whose list names whoever the program says.
fn owner_setting(ctx: &ExecCtx, program: &ProgramId, key: &str) -> Result<Option<Party>, Error> {
    let env = ctx.env();
    if env.origin == Origin::Program(program.clone()) {
        return Ok(None);
    }
    let owner = resource_of(ctx, program, key)?.owner;
    let actor = env.actor();
    let owns = owner.as_ref().is_some_and(|owner| actor.contains(owner));
    if !owns {
        return Err(unauthorized(format!(
            "only the owner of {key} in {program}, or {program} itself, sets its list: Resource answers whose it is, to ask through approvals"
        )));
    }
    Ok(owner)
}

fn known(ctx: &QueryCtx, list: &Ownership) -> Result<(), Error> {
    use identity_contract::{Query, Reply};
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    for number in list.accounts() {
        match ctx.query::<Query, Reply>(&identity, &Query::Profile { number })? {
            Reply::Profile(Some(_)) => {}
            Reply::Profile(None) => {
                return Err(not_found(format!(
                    "there is no account {number}: identity's Named finds one by its name"
                )));
            }
            other => return Err(unexpected_reply(&identity, "Profile", &other)),
        }
    }
    for program in list.programs() {
        match ctx.query::<Query, Reply>(
            &identity,
            &Query::OfProgram {
                program: program.clone(),
            },
        )? {
            Reply::Number(Some(_)) => {}
            Reply::Number(None) => {
                return Err(not_found(format!(
                    "there is no program {program}: programs' Programs lists what runs"
                )));
            }
            other => return Err(unexpected_reply(&identity, "OfProgram", &other)),
        }
    }
    Ok(())
}

pub(crate) fn list(
    ctx: &QueryCtx,
    program: &ProgramId,
    key: &str,
) -> Result<Option<Ownership>, Error> {
    let list = LISTS.get(ctx, &(NAMES.stored(ctx, program)?, key.to_owned()))?;
    list.map(|list| NAMES.ownership_now(ctx, list)).transpose()
}

pub(crate) fn resource_of(
    ctx: &QueryCtx,
    program: &ProgramId,
    key: &str,
) -> Result<Resource, Error> {
    ctx.resource(program.clone(), key)
}

pub(crate) fn writers_of(ctx: &QueryCtx, program: &ProgramId, key: &str) -> Result<Writers, Error> {
    writers(
        key,
        |at| list(ctx, program, at),
        |at| resource_of(ctx, program, at),
    )
}

pub(crate) fn lists(
    ctx: &QueryCtx,
    program: &ProgramId,
    page: &PageRequest,
) -> Result<PageResponse<Listed>, Error> {
    let kept_under = NAMES.stored(ctx, program)?;
    LISTS
        .range_of(ctx, &kept_under, page)?
        .try_map(|((_, key), list)| {
            let list = NAMES.ownership_now(ctx, list)?;
            Ok(Listed { key, list })
        })
}
