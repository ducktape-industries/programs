//! What a program may do on computers and does there: the vote lets it, and each computer's owner puts it
//! to work on theirs, with the powers and for the accounts they name.
use std::mem;

use abi::{AccountNumber, BlobId};
use halo_role::{
    Callers, Capability, Command, Grants, Placed, PlacementId, Removed, named_by_place,
};
use identity_role::Kind;
use program::{Error, ExecCtx, QueryCtx, not_found, unauthorized, unexpected_reply, wrong_state};

use crate::answers::live_code;
use crate::computers::keeps;
use crate::rows::{
    App, Approval, COMPUTERS, GRANTS, LAST_SLOT, Machine, OPTIONAL, PROGRAMS, Permits, SLOT_OF,
    Stands, WORKS_AT, Work, stands, with,
};

fn without<T: PartialEq>(mut held: Vec<T>, less: &[T]) -> Vec<T> {
    held.retain(|one| !less.contains(one));
    held
}

pub(crate) fn permit(
    ctx: &ExecCtx,
    program: String,
    add: Grants,
    optional: Vec<Capability>,
) -> Result<(), Error> {
    ctx.env().authority()?;
    let before = PROGRAMS.get(ctx, &program)?.unwrap_or_default();
    let now = Permits {
        grants: Grants {
            grants: with(before.grants.grants, add.grants),
            targets: with(before.grants.targets, add.targets),
        },
        optional: with(before.optional, optional),
    };
    let mut stood = Vec::new();
    let mut waits = Vec::new();
    for (_, key) in WORKS_AT.scan(ctx, WORKS_AT.prefix_of(&program))? {
        let was = stands(ctx, &key)?;
        waits.extend(was.listed(&key)?.awaits(&key, &program, &now));
        stood.push((key, was));
    }
    if !waits.is_empty() {
        return Err(wrong_state(format!(
            "{program} works on computers whose owners have not let it do this there. They sign first: {}",
            waits.join(", ")
        )));
    }
    GRANTS.put(ctx, &program, &now.grants);
    OPTIONAL.put(ctx, &program, &now.optional);
    PROGRAMS.put(ctx, &program, &now);
    for (key, was) in stood {
        keeps(ctx, &key, &was, was.computer.clone())?;
    }
    Ok(())
}

fn permitted(ctx: &QueryCtx, program: &String) -> Result<Permits, Error> {
    let permits = PROGRAMS.get(ctx, program)?;
    permits.ok_or_else(|| {
        wrong_state(format!(
            "the validators' vote lets {program} run on no computer yet"
        ))
    })
}

fn owned_by_sender(ctx: &ExecCtx, key: &[u8], was: &Stands) -> Result<Machine, Error> {
    let by = ctx.sender_account()?;
    let listed = was.listed(key)?;
    match listed.owner == Some(by) {
        true => Ok(listed),
        false => Err(unauthorized(format!(
            "only the owner of computer {} says what runs there, not account {by}",
            abi::hex(key)
        ))),
    }
}

impl Machine {
    /// The placement that `program` waits for, where it would be handed there what nobody let it do.
    fn awaits(&self, key: &[u8], program: &str, permits: &Permits) -> Option<String> {
        self.work(program)?;
        let unsaid = self.unsaid(program, permits);
        let does = with(self.named_by_a_place(program, permits), unsaid.clone());
        let place = halo_role::Op::Place {
            node: key.to_vec(),
            program: program.to_owned(),
            does,
            callers: Callers::Named(Vec::new()),
        };
        (!unsaid.is_empty()).then(|| place.written())
    }
}

/// A yes to one program would hand its power to another there that may have it, so it waits for the yes to
/// that one too.
fn hands_nobody_more(ctx: &QueryCtx, key: &[u8], now: &Machine) -> Result<(), Error> {
    for program in now.apps.keys() {
        if let Some(place) = now.awaits(key, program, &permitted(ctx, program)?) {
            return Err(wrong_state(format!(
                "{program} would do there what the computer's owner has not let it. That comes first: {place}"
            )));
        }
    }
    Ok(())
}

pub(crate) fn place(
    ctx: &ExecCtx,
    key: &Vec<u8>,
    program: String,
    does: Vec<Capability>,
    callers: Callers,
) -> Result<(), Error> {
    let was = stands(ctx, key)?;
    let mut now = owned_by_sender(ctx, key, &was)?;
    identity_role::in_person_or_agreed(ctx)?;
    let may_run = permitted(ctx, &program)?;
    if live_code(ctx, &program)?.is_none() {
        return Err(not_found(format!("no program {program} runs")));
    }
    let lacks = now.lacks(&may_run);
    if !lacks.is_empty() {
        let lacks: Vec<&str> = lacks.iter().map(|grant| grant.as_str()).collect();
        return Err(wrong_state(format!(
            "computer {} can do no {}, which {program} needs",
            abi::hex(key),
            lacks.join(", ")
        )));
    }
    let mut does = does;
    does.retain(|grant| named_by_place(*grant));
    let asked_for = [may_run.grants.grants, may_run.optional].concat();
    let waits_for_vote = without(does.clone(), &asked_for);
    let by = ctx.sender_account()?;
    let app = now.apps.entry(program).or_default();
    app.lets = with(mem::take(&mut app.lets), does);
    let work = match app.work.take() {
        Some(work) => work,
        None => Work {
            id: next_slot(ctx)?,
            by,
            since: ctx.env().height,
            callers: Some(vec![by]),
            cannot: None,
        },
    };
    let slot = work.id;
    let callers = match (work.callers.clone(), callers) {
        (Some(may), Callers::Named(named)) => Some(with(may, named)),
        _ => None,
    };
    app.work = Some(Work { callers, ..work });
    hands_nobody_more(ctx, key, &now)?;
    keeps(ctx, key, &was, Some(now))?;
    let placed = Placed {
        slot,
        waits_for_vote,
    };
    ctx.set_return_data(abi::encode(&placed));
    Ok(())
}

pub(crate) fn approve_command(
    ctx: &ExecCtx,
    key: &Vec<u8>,
    program: String,
    name: String,
    command: Command,
) -> Result<(), Error> {
    let was = stands(ctx, key)?;
    let mut now = was.listed(key)?;
    let by = ctx.sender_account()?;
    let person = match now.owner {
        Some(owner) => person_behind(ctx, owner)?,
        None => None,
    };
    if person != Some(by) {
        return Err(unauthorized(format!(
            "only a person approves what starts on computer {}: its owner, or whoever manages the agent that owns it",
            abi::hex(key)
        )));
    }
    identity_role::in_person_or_agreed(ctx)?;
    command.shows_whole(&name)?;
    let may_start = permitted(ctx, &program)?.grants.grants;
    if !may_start.contains(&Capability::Command) {
        return Err(wrong_state(format!(
            "the validators' vote lets {program} start no command on a computer"
        )));
    }
    let app = now.apps.entry(program).or_default();
    app.lets = with(mem::take(&mut app.lets), vec![Capability::Command]);
    let at = ctx.env().height;
    app.commands.insert(name, Approval { command, by, at });
    hands_nobody_more(ctx, key, &now)?;
    keeps(ctx, key, &was, Some(now))?;
    ctx.set_return_data(abi::encode(&Removed::default()));
    Ok(())
}

/// The account itself where it is a person's, else the person its managers end at.
fn person_behind(ctx: &QueryCtx, account: AccountNumber) -> Result<Option<AccountNumber>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let mut passed = Vec::new();
    let mut number = account;
    while !passed.contains(&number) {
        passed.push(number);
        let asked = identity_role::Query::Profile { number };
        let profile = match ctx.query(identity.clone(), &asked)? {
            identity_role::Reply::Profile(profile) => profile,
            other => return Err(unexpected_reply(&identity, "Profile", &other)),
        };
        number = match profile.map(|profile| profile.kind) {
            Some(Kind::User) => return Ok(Some(number)),
            Some(Kind::Program { manager, .. }) => manager,
            _ => return Ok(None),
        };
    }
    Ok(None)
}

fn next_slot(ctx: &ExecCtx) -> Result<PlacementId, Error> {
    let id = LAST_SLOT.get(ctx)?.unwrap_or_default() + 1;
    LAST_SLOT.put(ctx, &id);
    Ok(id)
}

fn slot(ctx: &QueryCtx, id: PlacementId) -> Result<(Vec<u8>, String), Error> {
    let slot = SLOT_OF.get(ctx, &id)?;
    slot.ok_or_else(|| not_found(format!("no program works anywhere as {id}")))
}

/// A computer ends a slot that it runs, and all its owner let the program do there ends with it.
pub(crate) fn stops(ctx: &ExecCtx, id: PlacementId) -> Result<(), Error> {
    the_computer_says(ctx, id, |_| None)
}

/// A computer says that it cannot run this code, which stands until another is live.
pub(crate) fn cannot(ctx: &ExecCtx, id: PlacementId, code: BlobId) -> Result<(), Error> {
    the_computer_says(ctx, id, |app| {
        let work = app.work.map(|work| Work {
            cannot: Some(code),
            ..work
        });
        Some(App { work, ..app })
    })
}

fn the_computer_says(
    ctx: &ExecCtx,
    id: PlacementId,
    change: impl FnOnce(App) -> Option<App>,
) -> Result<(), Error> {
    let (key, program) = slot(ctx, id)?;
    if ctx.env().signer()? != key {
        return Err(unauthorized(format!(
            "slot {id} is on another computer than the one that signs"
        )));
    }
    let was = stands(ctx, &key)?;
    let mut now = was.listed(&key)?;
    if let Some(app) = now.apps.remove(&program).and_then(change) {
        now.apps.insert(program, app);
    }
    keeps(ctx, &key, &was, Some(now))
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    let from = from.to_owned();
    let Some(permits) = PROGRAMS.get(ctx, &from)? else {
        return Ok(());
    };
    let to = to.to_owned();
    let mut stood = Vec::new();
    for (key, computer) in COMPUTERS.all(ctx)? {
        if computer.apps.contains_key(&from) {
            stood.push((stands(ctx, &key)?, key));
        }
    }
    PROGRAMS.remove(ctx, &from);
    GRANTS.remove(ctx, &from);
    OPTIONAL.remove(ctx, &from);
    PROGRAMS.put(ctx, &to, &permits);
    GRANTS.put(ctx, &to, &permits.grants);
    OPTIONAL.put(ctx, &to, &permits.optional);
    for (was, key) in stood {
        let mut now = was.listed(&key)?;
        if let Some(app) = now.apps.remove(&from) {
            now.apps.insert(to.clone(), app);
        }
        crate::rows::kept(ctx, &key, &was, Some(now))?;
    }
    Ok(())
}
