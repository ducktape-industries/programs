//! Who may write a key, and the ops that say so.
use abi::ProgramId;
use access_role::{
    Action, Kept, Need, Ownership, Party, Readable, Reader, Resource, Writers, ancestors,
};
use identity_role::{ReadingAccount as _, RequireAccount as _, account_of};
use program::{Error, ExecCtx, Origin, QueryCtx, invalid, not_found, unauthorized, wrong_state};

use crate::lists::{READERS, is_at_or_below, keep, of};

/// The list nearest the root among those set on the key or above it, or that its program keeps there.
pub(crate) fn writers(
    ctx: &QueryCtx,
    program: &ProgramId,
    key: &str,
    resource: impl Fn(&str) -> Result<Resource, Error>,
) -> Result<Writers, Error> {
    let lists = of(ctx, program)?;
    let mut decides = Writers::Anyone;
    for at in ancestors(key) {
        let Resource { owner, default } = resource(at)?;
        if let Some(list) = lists.get(at).cloned().or(default) {
            let at = at.to_owned();
            decides = Writers::Listed { at, owner, list };
        }
    }
    Ok(decides)
}

fn judged(
    ctx: &QueryCtx,
    program: &ProgramId,
    actor: &[Party],
    needs: &[Need],
    resource: impl Fn(&str) -> Result<Resource, Error>,
) -> Result<Option<String>, Error> {
    for Need { key, .. } in needs {
        let decides = writers(ctx, program, key, &resource)?;
        if decides.allows(actor) {
            continue;
        }
        let at = match &decides {
            Writers::Listed { at, .. } => at,
            Writers::Anyone => key,
        };
        return Ok(Some(format!(
            "the list on {at} of {program} leaves out who asks to write {key}: whoever owns {at} lets them in with SetList"
        )));
    }
    Ok(None)
}

pub(crate) fn check(
    ctx: &ExecCtx,
    program: &ProgramId,
    actor: &[Party],
    needs: &[Need],
) -> Result<(), Error> {
    ctx.env().kernel()?;
    let resource = |at: &str| ctx.resource(program.clone(), at);
    if let Some(refusal) = judged(ctx, program, actor, needs, resource)? {
        return Err(unauthorized(refusal));
    }
    let gone = needs.iter().filter(|need| need.action == Action::Delete);
    for need in gone {
        let mut lists = of(ctx, program)?;
        lists.retain(|key, _| !is_at_or_below(key, &need.key));
        keep(ctx, program, &lists);
    }
    Ok(())
}

pub(crate) fn judged_own(
    ctx: &QueryCtx,
    actor: &[Party],
    needs: &[Need],
    kept: &[Kept],
) -> Result<Option<String>, Error> {
    let Origin::Program(asker) = &ctx.env().origin else {
        return Err(unauthorized(
            "a program asks this of keys of its own: Writers says who may write a key of any",
        ));
    };
    judged(ctx, asker, actor, needs, |at| {
        let said = kept.iter().find(|kept| kept.key == at);
        said.map(|kept| kept.resource.clone())
            .ok_or_else(|| invalid(format!("kept leaves out whose {at} is: name it too")))
    })
}

pub(crate) fn readable(ctx: &QueryCtx, reader: Reader) -> Result<Readable, Error> {
    let listed = READERS.all(ctx)?;
    if listed.is_empty() {
        return Ok(Readable {
            account: None,
            unread: Vec::new(),
        });
    }
    let account = match reader {
        Reader::Account(account) => Some(account),
        Reader::Key(key) => ctx.key_reads_as(&key)?,
    };
    let reads = |accounts: &[u64]| account.is_some_and(|account| accounts.contains(&account));
    let unread = listed.into_iter().filter(|(_, accounts)| !reads(accounts));
    let unread = unread.map(|(name, _)| name).collect();
    Ok(Readable { account, unread })
}

/// Whose the key is, for whoever may say who writes it: its owner, or its own program for whomever.
fn owner_for(ctx: &ExecCtx, program: &ProgramId, key: &str) -> Result<Option<Party>, Error> {
    let env = ctx.env();
    if env.origin == Origin::Program(program.clone()) {
        return Ok(None);
    }
    let owner = ctx.resource(program.clone(), key)?.owner;
    let its_own = owner.filter(|owner| env.actor().contains(owner));
    its_own.map(Some).ok_or_else(|| {
        unauthorized(format!(
            "whoever owns {key} of {program} says who writes it: have them send this"
        ))
    })
}

fn are_there(ctx: &QueryCtx, list: &Ownership) -> Result<(), Error> {
    for number in list.accounts() {
        if !ctx.holds_account(number)? {
            return Err(not_found(format!(
                "there is no account {number}: identity's Find finds one by its name"
            )));
        }
    }
    for program in list.programs() {
        if account_of(ctx, program)?.is_none() {
            return Err(not_found(format!(
                "there is no program {program}: programs' Roster lists what runs"
            )));
        }
    }
    Ok(())
}

fn decides_above(ctx: &QueryCtx, program: &ProgramId, key: &str) -> Result<Option<String>, Error> {
    let resource = |at: &str| ctx.resource(program.clone(), at);
    Ok(match writers(ctx, program, key, resource)? {
        Writers::Listed { at, .. } if at != key => Some(at),
        _ => None,
    })
}

pub(crate) fn set(
    ctx: &ExecCtx,
    program: ProgramId,
    key: String,
    list: Option<Ownership>,
) -> Result<(), Error> {
    let owner = owner_for(ctx, &program, &key)?;
    let mut lists = of(ctx, &program)?;
    let Some(list) = list else {
        lists.remove(&key);
        keep(ctx, &program, &lists);
        return Ok(());
    };
    if let Some(at) = decides_above(ctx, &program, &key)? {
        return Err(wrong_state(format!(
            "the list on {at} decides {key} too: change that one, or clear it first"
        )));
    }
    let list = list.settled(owner.as_ref());
    are_there(ctx, &list)?;
    lists.insert(key, list);
    keep(ctx, &program, &lists);
    Ok(())
}

pub(crate) fn amend(
    ctx: &ExecCtx,
    program: ProgramId,
    key: String,
    add: Vec<Party>,
    remove: &[Party],
) -> Result<(), Error> {
    let resource = |at: &str| ctx.resource(program.clone(), at);
    let stands = match writers(ctx, &program, &key, resource)? {
        Writers::Anyone => Ownership::Anyone,
        Writers::Listed { list, .. } => list,
    };
    if stands == Ownership::Anyone {
        return owner_for(ctx, &program, &key).map(drop);
    }
    let stay = stands
        .listed()
        .iter()
        .filter(|party| !remove.contains(party));
    let parties = stay.cloned().chain(add).collect();
    set(ctx, program, key, Some(Ownership::Listed(parties)))
}

pub(crate) fn moved(ctx: &ExecCtx, program: ProgramId, from: &str, to: &str) -> Result<(), Error> {
    if ctx.env().origin != Origin::Program(program.clone()) {
        return Err(unauthorized(format!(
            "{program} alone moves the lists of its keys: its own op that renames one does it"
        )));
    }
    let lists = of(ctx, &program)?.into_iter().map(|(key, list)| {
        let rest = is_at_or_below(&key, from).then(|| key[from.len()..].to_owned());
        (rest.map_or(key, |rest| format!("{to}{rest}")), list)
    });
    keep(ctx, &program, &lists.collect());
    Ok(())
}
