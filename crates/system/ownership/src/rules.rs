//! The rules: the guard's verdict on each run the kernel reports, and each owner's op, over the
//! program's tables (the ownership program is never guarded).
use ::program::kernel::error_from;
use ::program::{
    AccountNumber, Error, ExecCtx, Principal, ProgramId, QueryCtx, Reply, already_exists, corrupt,
    invalid, not_found, unauthorized, wrong_state,
};
use std::collections::BTreeSet;

use abi::role;
use identity_role::{RequireAccount as _, account_of};
use ownership_contract::{
    Amended, Grouped, Guard, MembersSet, Of, Owned, Recorded, WhichGroup, WhichMembers, Whose,
};
pub(crate) use ownership_role::acting_account;
use ownership_role::{asked_to_sign, called, takes_out_nobody};
use store::{PageRequest, PageResponse, PageRows};

use crate::refusals::{as_sent, no_default, refuse_write, shown};
use crate::tables::{
    CONVERTED, DEFAULTS, EDITS, FOLLOWS, GROUP_STAMPS, GROUPS, LINKED, MEMBERS, MOVED, NAMES, NEXT,
    NEXT_GROUP, OFFERS, ONLY_ME_POLICIES, OPEN, OWNED, OWNERS, POLICIES, POLICY_STAMPS, RECORDS,
    SAYS, SAYS_NOTED, SWITCHED, SWITCHES_NOTED, WATCHERS,
};
use crate::{
    APPS_POLICY, Adopted, Group, GroupId, KEY_END, KeyEvent, Linked, ONLY_ME, OPEN_POLICY, Party,
    Policy, PolicyId, Reach, Record, Rule, Scope, ScopeDefault, Writers,
};

fn keep_policy(ctx: &ExecCtx, policy: &Policy) -> Result<(), Error> {
    if let Some(was) = POLICIES.get(ctx, &policy.id)? {
        SAYS.remove(ctx, &says(ctx, &was)?);
    }
    POLICIES.put(ctx, &policy.id, policy);
    note_switch(ctx, policy);
    note_what_it_says(ctx, policy)?;
    POLICY_STAMPS.put(ctx, &policy.id, &next_edit(ctx)?);
    Ok(())
}

fn note_switch(ctx: &ExecCtx, policy: &Policy) {
    if let Some(to) = policy.switched_to {
        SWITCHED.insert(ctx, &(to, policy.id));
    }
}

pub(crate) fn note_switches(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    SWITCHES_NOTED.page(ctx, &POLICIES, limit, |_, policy| {
        note_switch(ctx, &policy);
        Ok(())
    })
}

fn note_what_it_says(ctx: &ExecCtx, policy: &Policy) -> Result<(), Error> {
    if !policy.retired {
        SAYS.insert(ctx, &says(ctx, policy)?);
    }
    Ok(())
}

pub(crate) fn note_what_they_say(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    SAYS_NOTED.page(ctx, &POLICIES, limit, |_, policy| {
        note_what_it_says(ctx, &policy)
    })
}

fn says(ctx: &QueryCtx, policy: &Policy) -> Result<(Vec<u8>, [u8; 32], PolicyId), Error> {
    let owner = key(ctx, &policy.owner)?;
    Ok((owner, let_write(ctx, &policy.write)?, policy.id))
}

/// The same for two lists of the same parties, in any order and by any id a program ran under.
fn let_write(ctx: &QueryCtx, write: &Writers) -> Result<[u8; 32], Error> {
    let (reach, listed) = match write {
        Writers::Anyone => (Reach::Anyone, &[][..]),
        Writers::Owner => (Reach::Owner, &[][..]),
        Writers::Listed(parties) => (Reach::Listed, parties.as_slice()),
    };
    let listed = listed.iter().map(|party| key(ctx, party));
    let listed: BTreeSet<Vec<u8>> = listed.collect::<Result<_, _>>()?;
    Ok(ctx.sha256(abi::encode(&(reach, listed))))
}

fn next_edit(ctx: &ExecCtx) -> Result<u64, Error> {
    EDITS.update(ctx, |edits| *edits += 1)
}

fn stamp_group(ctx: &ExecCtx, id: GroupId) -> Result<(), Error> {
    GROUP_STAMPS.put(ctx, &id, &next_edit(ctx)?);
    Ok(())
}

pub(crate) fn revision(ctx: &QueryCtx, id: PolicyId) -> Result<Option<u64>, Error> {
    let Some(mut policy) = POLICIES.get(ctx, &id)? else {
        return Ok(None);
    };
    let mut revision = 0;
    loop {
        revision = revision.max(stamped(ctx, &policy)?);
        let Some(next) = policy.switched_to else {
            return Ok(Some(revision));
        };
        policy = self::policy(ctx, next)?;
    }
}

fn stamped(ctx: &QueryCtx, policy: &Policy) -> Result<u64, Error> {
    let listed = match &policy.write {
        Writers::Listed(parties) => parties.as_slice(),
        Writers::Anyone | Writers::Owner => &[],
    };
    let mut stamp = POLICY_STAMPS.get(ctx, &policy.id)?.unwrap_or(0);
    for party in std::iter::once(&policy.owner).chain(listed) {
        if let Party::Group(group) = party {
            stamp = stamp.max(GROUP_STAMPS.get(ctx, group)?.unwrap_or(0));
        }
    }
    Ok(stamp)
}

fn renamed_party(ctx: &QueryCtx, party: Party) -> Result<Party, Error> {
    match party {
        Party::Program(program) => Ok(Party::Program(NAMES.now(ctx, &program)?)),
        Party::Account(_) | Party::Group(_) | Party::Vote => Ok(party),
    }
}

pub(crate) fn policy_of(ctx: &QueryCtx, id: PolicyId) -> Result<Option<Policy>, Error> {
    let Some(policy) = POLICIES.get(ctx, &id)? else {
        return Ok(None);
    };
    let write = match policy.write {
        Writers::Listed(parties) => {
            let now = parties.into_iter().map(|party| renamed_party(ctx, party));
            Writers::Listed(now.collect::<Result<_, _>>()?)
        }
        Writers::Anyone | Writers::Owner => policy.write,
    };
    Ok(Some(Policy {
        owner: renamed_party(ctx, policy.owner)?,
        write,
        ..policy
    }))
}

fn key(ctx: &QueryCtx, party: &Party) -> Result<Vec<u8>, Error> {
    Ok(match party {
        Party::Program(program) => abi::encode(&Party::Program(NAMES.stored(ctx, program)?)),
        Party::Account(_) | Party::Group(_) | Party::Vote => abi::encode(party),
    })
}

fn scope_key(ctx: &QueryCtx, scope: &Scope) -> Result<Vec<u8>, Error> {
    Ok(match scope {
        Scope::Program(program) => abi::encode(&Scope::Program(NAMES.stored(ctx, program)?)),
        Scope::Kind(_) | Scope::Global => abi::encode(scope),
    })
}

// Q5: the actor is the account the frame acts as; a run that acts as no account is its program's.
fn actor_of(guard: &Guard) -> Party {
    match &guard.sender {
        Some(abi::Principal::Account(number)) => Party::Account(*number),
        Some(abi::Principal::System) | None => Party::Program(guard.program.clone()),
    }
}

fn me(ctx: &ExecCtx) -> Result<Party, Error> {
    if ctx.env().authority().is_ok() {
        return Ok(Party::Vote);
    }
    Ok(Party::Account(ctx.sender_account()?))
}

fn acts_as(ctx: &QueryCtx, party: &Party, me: &Party) -> Result<bool, Error> {
    if *me == Party::Vote {
        return Ok(true);
    }
    is(ctx, party, me)
}

pub(crate) fn guard(ctx: &ExecCtx, guard: Guard) -> Result<(), Error> {
    ctx.env().kernel()?;
    let actor = actor_of(&guard);
    // every check first, then every write, so a refusal writes nothing
    let mut claimed = Vec::new();
    let mut dropped = Vec::new();
    for write in guard.writes {
        let at = (guard.program.clone(), write.key);
        let record = kept_at(ctx, &at)?;
        let created = !write.existed && write.kept;
        match (created, write.claimed, record) {
            (true, Some(kind), stale) => claimed.push((at, stale, kind)),
            (_, _, Some(record)) => {
                let policy = effective(ctx, record.policy)?;
                if !admits(ctx, &policy, &record.owner, &actor)? {
                    let built_in = is_built_in(ctx, &policy)?;
                    return refuse_write(ctx, &actor, &at, &record, &policy, built_in);
                }
                if !write.kept {
                    dropped.push((at, record));
                }
            }
            // no record and no claim: a shared key, or one whose owner its program is to record
            // (`Adopt`)
            (_, _, None) => {}
        }
    }
    for ((program, key), stale, kind) in claimed {
        if let Some(stale) = stale {
            LINKED.remove(ctx, &(stale.policy, program.clone(), key.clone()));
        }
        let policy = default_for(ctx, &actor, Some(&kind), &program)?;
        let record = Record {
            owner: actor.clone(),
            policy,
            kind: Some(kind),
        };
        RECORDS.put(ctx, &(program.clone(), key.clone()), &record);
        LINKED.insert(ctx, &(policy, program, key));
    }
    for ((program, key), record) in dropped {
        LINKED.remove(ctx, &(record.policy, program.clone(), key.clone()));
        RECORDS.remove(ctx, &(program, key));
    }
    Ok(())
}

// The policy that governs a record linked to `id`: `id`'s, or the one a switch moved it to.
pub(crate) fn effective(ctx: &QueryCtx, id: PolicyId) -> Result<Policy, Error> {
    let mut policy = policy(ctx, id)?;
    while let Some(next) = policy.switched_to {
        policy = self::policy(ctx, next)?;
    }
    Ok(policy)
}

fn policy(ctx: &QueryCtx, id: PolicyId) -> Result<Policy, Error> {
    policy_of(ctx, id)?.ok_or_else(|| {
        not_found(format!(
            "no policy #{id}: Policies lists an owner's, by number and name"
        ))
    })
}

fn admits(ctx: &QueryCtx, policy: &Policy, owner: &Party, actor: &Party) -> Result<bool, Error> {
    if is(ctx, owner, actor)? {
        return Ok(true);
    }
    match &policy.write {
        Writers::Anyone => Ok(true),
        Writers::Owner => Ok(false),
        Writers::Listed(parties) => {
            for party in parties {
                if is(ctx, party, actor)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
    }
}

// Whether `party` is `actor`: the same party, or a program and the account it acts as (Q5).
fn is(ctx: &QueryCtx, party: &Party, actor: &Party) -> Result<bool, Error> {
    match (party, actor) {
        (party, actor) if party == actor => Ok(true),
        (Party::Program(program), Party::Account(number))
        | (Party::Account(number), Party::Program(program)) => {
            Ok(account_of(ctx, program)? == Some(*number))
        }
        (Party::Group(group), actor) => {
            let account = acting_account(ctx, actor)?;
            Ok(account.is_some_and(|account| MEMBERS.has(ctx, &(*group, account))))
        }
        _ => Ok(false),
    }
}

fn exists(ctx: &QueryCtx, party: &Party) -> Result<bool, Error> {
    match party {
        Party::Program(program) => Ok(account_of(ctx, program)?.is_some()),
        Party::Account(number) => ctx.holds_account(*number),
        Party::Vote => Ok(true),
        Party::Group(group) => Ok(GROUPS.has(ctx, group)),
    }
}

fn default_for(
    ctx: &ExecCtx,
    owner: &Party,
    kind: Option<&str>,
    program: &ProgramId,
) -> Result<PolicyId, Error> {
    let scopes = kind
        .map(|kind| Scope::Kind(kind.to_owned()))
        .into_iter()
        .chain([Scope::Program(program.clone()), Scope::Global]);
    let owner_key = key(ctx, owner)?;
    for scope in scopes {
        if let Some(id) = DEFAULTS.get(ctx, &(owner_key.clone(), scope_key(ctx, &scope)?))? {
            return Ok(id);
        }
    }
    only_me(ctx, owner)
}

// The owner's open policy, made the first time it is needed (Q2: never edited or retired).
fn open_of(ctx: &ExecCtx, owner: &Party) -> Result<PolicyId, Error> {
    let owner_key = key(ctx, owner)?;
    if let Some(id) = OPEN.get(ctx, &owner_key)? {
        return Ok(id);
    }
    let id = made(ctx, owner, OPEN_POLICY.into(), Writers::Anyone)?;
    OPEN.put(ctx, &owner_key, &id);
    Ok(id)
}

fn made(ctx: &ExecCtx, owner: &Party, name: String, write: Writers) -> Result<PolicyId, Error> {
    let id = NEXT.update(ctx, |next| *next += 1)?;
    let policy = Policy {
        id,
        owner: owner.clone(),
        name,
        write,
        retired: false,
        switched_to: None,
    };
    keep_policy(ctx, &policy)?;
    OWNED.insert(ctx, &(key(ctx, owner)?, id));
    Ok(id)
}

fn is_built_in(ctx: &QueryCtx, policy: &Policy) -> Result<bool, Error> {
    let owner = key(ctx, &policy.owner)?;
    Ok(OPEN.get(ctx, &owner)? == Some(policy.id)
        || ONLY_ME_POLICIES.get(ctx, &owner)? == Some(policy.id))
}

// `id`, which `me` must own.
fn mine(ctx: &ExecCtx, id: PolicyId, me: &Party) -> Result<Policy, Error> {
    let policy = policy(ctx, id)?;
    if !acts_as(ctx, &policy.owner, me)? {
        return Err(unauthorized(format!(
            "policy {} (#{id}) is {}'s to change. {}",
            policy.name,
            policy.owner,
            asked_to_sign(ctx, &policy.owner, "this op")?
        )));
    }
    Ok(policy)
}

fn changeable(ctx: &ExecCtx, id: PolicyId, me: &Party) -> Result<Policy, Error> {
    let policy = mine(ctx, id, me)?;
    if is_built_in(ctx, &policy)? {
        return Err(wrong_state(format!(
            "#{id} is {}'s built-in policy {}, which never changes: LetWrite lets somebody write one item, and Create makes a policy for several",
            policy.owner, policy.name
        )));
    }
    Ok(policy)
}

pub(crate) fn create(ctx: &ExecCtx, name: String, write: Writers) -> Result<(), Error> {
    let me = me(ctx)?;
    let id = made(ctx, &me, name, write)?;
    ctx.set_return_data(abi::encode(&id));
    Ok(())
}

// A policy the sender may change, refused once its items were switched to another: a change to it
// would reach none of them.
fn governing(ctx: &ExecCtx, id: PolicyId) -> Result<Policy, Error> {
    let policy = changeable(ctx, id, &me(ctx)?)?;
    match policy.switched_to {
        Some(to) => Err(switched(&policy, &effective(ctx, to)?)),
        None => Ok(policy),
    }
}

fn switched(from: &Policy, governs: &Policy) -> Error {
    wrong_state(format!(
        "policy {} (#{}) handed its items to {} (#{}), which says who may write them now",
        from.name, from.id, governs.name, governs.id
    ))
}

fn policy_changed(ctx: &ExecCtx, was: &Policy, now: Policy) -> Result<(), Error> {
    if *was == now {
        return Ok(());
    }
    keep_policy(ctx, &now)
}

pub(crate) fn edit(ctx: &ExecCtx, id: PolicyId, name: String, write: Writers) -> Result<(), Error> {
    let policy = governing(ctx, id)?;
    let edited = Policy {
        name,
        write,
        ..policy.clone()
    };
    policy_changed(ctx, &policy, edited)
}

// Two may take out one party at once, so whoever may make the change is answered whom it did not
// find; for whoever may not, nobody is asked to sign a change that takes out nobody.
fn taken_out(ctx: &ExecCtx, policy: &Policy, owner: &Party, remove: &[Party]) -> Result<(), Error> {
    let not_listed = policy.write.missing(remove);
    if !not_listed.is_empty() && !acts_as(ctx, owner, &me(ctx)?)? {
        let list = format!("policy {} (#{})", policy.name, policy.id);
        let why = takes_out_nobody(ctx, &list, &policy.write, &not_listed)?;
        return Err(invalid(why));
    }
    ctx.set_return_data(abi::encode(&Amended { not_listed }));
    Ok(())
}

pub(crate) fn amend(
    ctx: &ExecCtx,
    id: PolicyId,
    name: Option<String>,
    add: &[Party],
    remove: &[Party],
) -> Result<(), Error> {
    let stands = policy(ctx, id)?;
    taken_out(ctx, &stands, &stands.owner, remove)?;
    let policy = governing(ctx, id)?;
    let amended = Policy {
        name: name.unwrap_or_else(|| policy.name.clone()),
        write: policy.write.clone().amended(add, remove),
        ..policy.clone()
    };
    policy_changed(ctx, &policy, amended)
}

pub(crate) fn regrant(
    ctx: &ExecCtx,
    id: PolicyId,
    name: Option<String>,
    to: Reach,
    add: &[Party],
    remove: &[Party],
) -> Result<(), Error> {
    let stands = policy(ctx, id)?;
    taken_out(ctx, &stands, &stands.owner, remove)?;
    let policy = governing(ctx, id)?;
    let write = match (to, &policy.write) {
        (Reach::Anyone, _) => Writers::Anyone,
        (Reach::Owner, _) => Writers::Owner,
        (Reach::Listed, Writers::Listed(parties)) => {
            Writers::Listed(parties.clone()).amended(add, remove)
        }
        (Reach::Listed, Writers::Anyone | Writers::Owner) => {
            Writers::Listed(Vec::new()).amended(add, remove)
        }
    };
    let regranted = Policy {
        name: name.unwrap_or_else(|| policy.name.clone()),
        write,
        ..policy.clone()
    };
    policy_changed(ctx, &policy, regranted)
}

pub(crate) fn retire(ctx: &ExecCtx, id: PolicyId) -> Result<(), Error> {
    let policy = governing(ctx, id)?;
    if policy.retired {
        return Ok(());
    }
    retired(ctx, policy, None)
}

pub(crate) fn switch(ctx: &ExecCtx, from: PolicyId, to: PolicyId) -> Result<(), Error> {
    if from == to {
        return Err(invalid("a policy is switched to another one"));
    }
    let me = me(ctx)?;
    let policy = changeable(ctx, from, &me)?;
    if let Some(already) = policy.switched_to {
        let governs = effective(ctx, already)?;
        return match [already, governs.id].contains(&to) {
            true => Ok(()),
            false => Err(switched(&policy, &governs)),
        };
    }
    let target = self::policy(ctx, to)?;
    if !acts_as(ctx, &target.owner, &me)? {
        return Err(invalid(format!(
            "a policy hands its items to another of its owner's: policy {} (#{from}) is {}'s and policy {} (#{to}) is {}'s",
            policy.name, policy.owner, target.name, target.owner
        )));
    }
    if target.retired {
        return Err(wrong_state(format!(
            "#{to} is retired: Policies lists the owner's, and which of them are not"
        )));
    }
    retired(ctx, policy, Some(to))
}

// Retires `policy` (and points it at `to`), dropping every default of its owner that names it.
fn retired(ctx: &ExecCtx, policy: Policy, to: Option<PolicyId>) -> Result<(), Error> {
    let owner = key(ctx, &policy.owner)?;
    for ((holder, scope), id) in DEFAULTS.scan(ctx, DEFAULTS.prefix_of(&owner))? {
        if id == policy.id {
            DEFAULTS.remove(ctx, &(holder, scope));
        }
    }
    keep_policy(
        ctx,
        &Policy {
            retired: true,
            switched_to: to,
            ..policy
        },
    )?;
    Ok(())
}

fn current(ctx: &QueryCtx, program: &ProgramId) -> Result<ProgramId, Error> {
    let mut now = program.clone();
    let mut seen = BTreeSet::from([now.clone()]);
    while let Some(to) = MOVED.get(ctx, &now)? {
        if !seen.insert(to.clone()) {
            break;
        }
        now = to;
    }
    Ok(now)
}

pub(crate) fn id_now(ctx: &QueryCtx, program: &ProgramId) -> Result<ProgramId, Error> {
    ctx.runs_as(program)
}

pub(crate) fn party_now(ctx: &QueryCtx, party: Party) -> Result<Party, Error> {
    match party {
        Party::Program(program) => Ok(Party::Program(id_now(ctx, &program)?)),
        Party::Account(_) | Party::Group(_) | Party::Vote => Ok(party),
    }
}

pub(crate) fn parties_now(ctx: &QueryCtx, parties: Vec<Party>) -> Result<Vec<Party>, Error> {
    let now = parties.into_iter().map(|party| party_now(ctx, party));
    now.collect()
}

pub(crate) fn writers_now(ctx: &QueryCtx, write: Writers) -> Result<Writers, Error> {
    match write {
        Writers::Listed(parties) => Ok(Writers::Listed(parties_now(ctx, parties)?)),
        Writers::Anyone | Writers::Owner => Ok(write),
    }
}

pub(crate) fn scope_now(ctx: &QueryCtx, scope: Scope) -> Result<Scope, Error> {
    match scope {
        Scope::Program(program) => Ok(Scope::Program(id_now(ctx, &program)?)),
        Scope::Kind(_) | Scope::Global => Ok(scope),
    }
}

pub(crate) fn adopted_now(ctx: &QueryCtx, items: Vec<Adopted>) -> Result<Vec<Adopted>, Error> {
    let item_now = |item: Adopted| -> Result<Adopted, Error> {
        let rule = match item.rule {
            Rule::List { at, by, write } => Rule::List {
                at,
                by: party_now(ctx, by)?,
                write: writers_now(ctx, write)?,
            },
            Rule::Open | Rule::OwnerOnly => item.rule,
        };
        Ok(Adopted {
            owner: party_now(ctx, item.owner)?,
            rule,
            ..item
        })
    };
    items.into_iter().map(item_now).collect()
}

type At = (ProgramId, Vec<u8>);

fn placed(ctx: &QueryCtx, at: &At) -> Result<Option<(At, Record)>, Error> {
    let mut here = at.clone();
    let mut seen = BTreeSet::new();
    loop {
        if !seen.insert(here.0.clone()) {
            return Ok(None);
        }
        if let Some(mut record) = RECORDS.get(ctx, &here)? {
            if let Party::Program(owner) = &record.owner {
                record.owner = Party::Program(current(ctx, owner)?);
            }
            return Ok(Some((here, record)));
        }
        match FOLLOWS.get(ctx, &here.0)? {
            Some(from) => here.0 = from,
            None => return Ok(None),
        }
    }
}

fn kept_at(ctx: &ExecCtx, at: &At) -> Result<Option<Record>, Error> {
    let Some((here, record)) = placed(ctx, at)? else {
        return Ok(None);
    };
    if here != *at {
        rekey(ctx, &record, &here, at);
    }
    Ok(Some(record))
}

// A program keeps an item under the table it is in, the name people know it by and, after a text,
// two closing bytes. Whoever sends that name alone (a path, or what a refusal showed) is answered
// with the whole key, looked for once in each table the program keeps items in.
fn whole_key(ctx: &QueryCtx, program: &ProgramId, name: &[u8]) -> Result<Option<Vec<u8>>, Error> {
    let kept =
        |key: &[u8]| Ok::<_, Error>(placed(ctx, &(program.clone(), key.to_vec()))?.is_some());
    let ended = [name, KEY_END].concat();
    if kept(&ended)? {
        return Ok(Some(ended));
    }
    let mut past = Vec::new();
    loop {
        let from = RECORDS.key(&(program.clone(), past));
        let next = RECORDS.batch(ctx, Some(&from), 1)?.rows.into_iter().next();
        let Some(((_, key), _)) = next.filter(|((of, _), _)| of == program) else {
            return Ok(None);
        };
        let Some(end) = key.iter().position(|byte| *byte == b'/') else {
            return Ok(None);
        };
        let whole = [&key[..=end], ended.as_slice()].concat();
        if kept(&whole)? {
            return Ok(Some(whole));
        }
        past = [&key[..end], [b'/' + 1].as_slice()].concat();
    }
}

fn no_item(ctx: &QueryCtx, program: &ProgramId, key: &[u8]) -> Result<Error, Error> {
    let found = match whole_key(ctx, program, key)? {
        Some(whole) => format!("the item's whole key is {}", as_sent(&whole)),
        None => format!(
            "{program}'s own queries answer an item's key, and Linked lists the keys of a policy's items"
        ),
    };
    Ok(not_found(format!(
        "{program} keeps no item at key {}: {found}",
        shown(key)
    )))
}

fn recorded(ctx: &ExecCtx, program: &ProgramId, key: &[u8]) -> Result<Record, Error> {
    match kept_at(ctx, &(program.clone(), key.to_vec()))? {
        Some(record) => Ok(record),
        None => Err(no_item(ctx, program, key)?),
    }
}

fn owned_record(
    ctx: &ExecCtx,
    program: &ProgramId,
    key: &[u8],
    me: &Party,
) -> Result<Record, Error> {
    let record = recorded(ctx, program, key)?;
    if !acts_as(ctx, &record.owner, me)? {
        return Err(unauthorized(format!(
            "{} of {program} is {}'s to link or hand over. {}",
            shown(key),
            record.owner,
            asked_to_sign(ctx, &record.owner, "this op")?
        )));
    }
    Ok(record)
}

pub(crate) fn relink(
    ctx: &ExecCtx,
    program: ProgramId,
    key: Vec<u8>,
    id: PolicyId,
) -> Result<(), Error> {
    let record = owned_record(ctx, &program, &key, &me(ctx)?)?;
    if record.policy == id {
        return Ok(());
    }
    let policy = policy(ctx, id)?;
    if policy.owner != record.owner {
        return Err(invalid(format!(
            "an item links to a policy of its owner's: this item is {}'s and policy #{id} is {}'s. LetWrite lets a party write an item with no policy made first",
            record.owner, policy.owner
        )));
    }
    if policy.retired {
        return Err(wrong_state(format!(
            "#{id} is retired: Policies lists the owner's, and which of them are not"
        )));
    }
    record_linked(ctx, (program, key), &record, id);
    Ok(())
}

fn record_linked(ctx: &ExecCtx, at: At, record: &Record, policy: PolicyId) {
    let linked = Record {
        policy,
        ..record.clone()
    };
    record_replaced(ctx, at, record, &linked);
}

pub(crate) fn amend_item(
    ctx: &ExecCtx,
    at: At,
    name: String,
    add: &[Party],
    remove: &[Party],
    like: Option<PolicyId>,
) -> Result<(), Error> {
    let stands = recorded(ctx, &at.0, &at.1)?;
    let governs = effective(ctx, stands.policy)?;
    taken_out(ctx, &governs, &stands.owner, remove)?;
    let record = owned_record(ctx, &at.0, &at.1, &me(ctx)?)?;
    let write = governs.write.clone().amended_for_item(add, remove);
    if write == governs.write {
        return Ok(());
    }
    linked_to(ctx, at, &record, name, write, like)
}

pub(crate) fn set_item(
    ctx: &ExecCtx,
    at: At,
    name: String,
    write: Writers,
    like: Option<PolicyId>,
) -> Result<(), Error> {
    let by_its_program = itself(ctx).is_ok_and(|program| program == at.0);
    let record = match by_its_program {
        true => recorded(ctx, &at.0, &at.1)?,
        false => owned_record(ctx, &at.0, &at.1, &me(ctx)?)?,
    };
    let write = write.amended_for_item(&[], &[]);
    if effective(ctx, record.policy)?.write.lets_the_same(&write) {
        return Ok(());
    }
    linked_to(ctx, at, &record, name, write, like)
}

fn linked_to(
    ctx: &ExecCtx,
    at: At,
    record: &Record,
    name: String,
    write: Writers,
    like: Option<PolicyId>,
) -> Result<(), Error> {
    let policy = match saying(ctx, like, &record.owner, &write)? {
        Some(id) => id,
        None => made(ctx, &record.owner, name, write)?,
    };
    record_linked(ctx, at, record, policy);
    Ok(())
}

/// A policy of `owner`'s that lets exactly `write` write now: `like` where it does, else any other.
fn saying(
    ctx: &QueryCtx,
    like: Option<PolicyId>,
    owner: &Party,
    write: &Writers,
) -> Result<Option<PolicyId>, Error> {
    let seen = like.map(|id| policy_of(ctx, id)).transpose()?.flatten();
    let fits = |policy: &Policy| {
        policy.owner == *owner && !policy.retired && policy.write.lets_the_same(write)
    };
    if let Some(policy) = seen.filter(fits) {
        return Ok(Some(policy.id));
    }
    let theirs = SAYS.prefix_of(&(key(ctx, owner)?, let_write(ctx, write)?));
    let first = SAYS.scan(ctx, theirs.limit(1))?;
    Ok(first.first().map(|(_, _, id)| *id))
}

fn record_replaced(ctx: &ExecCtx, at: At, was: &Record, now: &Record) {
    LINKED.remove(ctx, &(was.policy, at.0.clone(), at.1.clone()));
    LINKED.insert(ctx, &(now.policy, at.0.clone(), at.1.clone()));
    RECORDS.put(ctx, &at, now);
}

pub(crate) fn transfer(
    ctx: &ExecCtx,
    program: ProgramId,
    key: Vec<u8>,
    to: Party,
) -> Result<(), Error> {
    let at = (program.clone(), key.clone());
    if kept_at(ctx, &at)?.is_some_and(|record| record.owner == to) {
        return Ok(());
    }
    let record = owned_record(ctx, &program, &key, &me(ctx)?)?;
    if !exists(ctx, &to)? {
        return Err(not_found(format!(
            "there is no {to}: read whose number it is first (identity's Find, or Groups for a team)"
        )));
    }
    let handed = Record {
        policy: default_for(ctx, &to, record.kind.as_deref(), &program)?,
        owner: to,
        kind: record.kind.clone(),
    };
    record_replaced(ctx, (program.clone(), key.clone()), &record, &handed);
    if let Some(mut payload) = watching(ctx, &program)? {
        payload.extend(abi::encode(&KeyEvent::Transferred { key: key.clone() }));
        ctx.emit_raw(program.clone(), payload, Reply::Wanted);
    }
    resource_trait::changed_hands(ctx, program, key);
    Ok(())
}

pub(crate) fn watch(ctx: &ExecCtx, deliver: Vec<u8>) -> Result<(), Error> {
    let program = itself(ctx)?;
    let watcher = NAMES.stored(ctx, &program)?;
    match deliver.is_empty() {
        true => WATCHERS.remove(ctx, &watcher),
        false => WATCHERS.put(ctx, &watcher, &deliver),
    }
    Ok(())
}

pub(crate) fn watching(ctx: &QueryCtx, program: &ProgramId) -> Result<Option<Vec<u8>>, Error> {
    WATCHERS.get(ctx, &NAMES.stored(ctx, program)?)
}

fn rekey(ctx: &ExecCtx, record: &Record, from: &At, to: &At) {
    LINKED.remove(ctx, &(record.policy, from.0.clone(), from.1.clone()));
    LINKED.insert(ctx, &(record.policy, to.0.clone(), to.1.clone()));
    RECORDS.remove(ctx, from);
    RECORDS.put(ctx, to, record);
}

fn itself(ctx: &ExecCtx) -> Result<ProgramId, Error> {
    let program = ctx.env().sending_program()?;
    let own = account_of(ctx, &program)?;
    let as_itself =
        matches!(ctx.env().sender, Some(Principal::Account(number)) if Some(number) == own);
    if !as_itself {
        return Err(unauthorized(
            "a program acts on its own keys' records in its own message, as its own account",
        ));
    }
    Ok(program)
}

pub(crate) fn moved(ctx: &ExecCtx, from_key: Vec<u8>, to_key: Vec<u8>) -> Result<(), Error> {
    let program = itself(ctx)?;
    let from = (program.clone(), from_key);
    let to = (program.clone(), to_key);
    let record = kept_at(ctx, &from)?.ok_or_else(|| {
        not_found(format!(
            "{program} keeps no owned {}",
            design::preview(&from.1)
        ))
    })?;
    if placed(ctx, &to)?.is_some() {
        return Err(already_exists(format!(
            "{program}'s {} is recorded already",
            design::preview(&to.1)
        )));
    }
    rekey(ctx, &record, &from, &to);
    Ok(())
}

pub(crate) fn offer(ctx: &ExecCtx, to: ProgramId) -> Result<(), Error> {
    let from = itself(ctx)?;
    if to == from {
        return Err(invalid("a program offers its records to another program"));
    }
    if account_of(ctx, &to)?.is_none() {
        return Err(not_found(format!("there is no program {to}")));
    }
    OFFERS.insert(ctx, &offer_key(ctx, &from, &to)?);
    Ok(())
}

pub(crate) fn withdraw(ctx: &ExecCtx, to: ProgramId) -> Result<(), Error> {
    let from = itself(ctx)?;
    OFFERS.remove(ctx, &offer_key(ctx, &from, &to)?);
    Ok(())
}

fn offer_key(ctx: &QueryCtx, from: &str, to: &str) -> Result<(ProgramId, ProgramId), Error> {
    Ok((NAMES.stored(ctx, from)?, NAMES.stored(ctx, to)?))
}

pub(crate) fn take(
    ctx: &ExecCtx,
    from: ProgramId,
    keys: Vec<(Vec<u8>, Vec<u8>)>,
) -> Result<(), Error> {
    let to = itself(ctx)?;
    let offered = OFFERS.has(ctx, &offer_key(ctx, &from, &to)?);
    for (from_key, to_key) in keys {
        let given = (from.clone(), from_key);
        let Some(record) = kept_at(ctx, &given)? else {
            continue;
        };
        if !offered {
            return Err(unauthorized(format!(
                "{from} offers {to} none of its records"
            )));
        }
        let taken = (to.clone(), to_key);
        if placed(ctx, &taken)?.is_some() {
            return Err(already_exists(format!(
                "{to}'s {} is recorded already",
                design::preview(&taken.1)
            )));
        }
        rekey(ctx, &record, &given, &taken);
    }
    Ok(())
}

pub(crate) fn set_default(ctx: &ExecCtx, scope: Scope, id: Option<PolicyId>) -> Result<(), Error> {
    let me = me(ctx)?;
    let at = (key(ctx, &me)?, scope_key(ctx, &scope)?);
    let Some(id) = id else {
        DEFAULTS.remove(ctx, &at);
        return Ok(());
    };
    let policy = match policy_of(ctx, id)? {
        Some(policy) if acts_as(ctx, &policy.owner, &me)? => policy,
        found => {
            let group = GROUPS.get(ctx, &id)?;
            return Err(no_default(ctx, id, found, group, &me)?);
        }
    };
    if policy.retired {
        return Err(wrong_state(format!(
            "#{id} is retired: Policies lists the owner's, and which of them are not"
        )));
    }
    DEFAULTS.put(ctx, &at, &id);
    Ok(())
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    FOLLOWS.put(ctx, &to.to_owned(), &from.to_owned());
    MOVED.put(ctx, &from.to_owned(), &to.to_owned());
    NAMES.follow(ctx, from, to)
}

pub(crate) fn record(
    ctx: &QueryCtx,
    program: ProgramId,
    key: Vec<u8>,
) -> Result<Option<Record>, Error> {
    Ok(placed(ctx, &(program, key))?.map(|(_, record)| record))
}

/// Whose something is, and the policy that governs it now.
pub(crate) fn rule(
    ctx: &QueryCtx,
    of: Of,
    asked: Vec<AccountNumber>,
) -> Result<Option<Owned>, Error> {
    let (program, key) = match of {
        Of::Policy(id) => return governed(ctx, id, None, asked),
        Of::Item { program, key } => (id_now(ctx, &program)?, key),
    };
    match record(ctx, program.clone(), key.clone())? {
        Some(record) => governed(ctx, record.policy, Some(record.owner), asked),
        None if is_a_name(ctx, &program, &key)? => Err(no_item(ctx, &program, &key)?),
        None => Ok(None),
    }
}

fn governed(
    ctx: &QueryCtx,
    linked: PolicyId,
    owner: Option<Party>,
    asked: Vec<AccountNumber>,
) -> Result<Option<Owned>, Error> {
    let Some(revision) = revision(ctx, linked)? else {
        return Ok(None);
    };
    let governs = effective(ctx, linked)?;
    let owner = owner.unwrap_or_else(|| governs.owner.clone());
    let mut lets = Vec::new();
    for account in asked {
        if admits(ctx, &governs, &owner, &Party::Account(account))? {
            lets.push(account);
        }
    }
    Ok(Some(Owned {
        owner,
        policy: governs.id,
        policy_owner: governs.owner,
        name: governs.name,
        write: governs.write,
        retired: governs.retired,
        revision,
        lets,
    }))
}

/// Whether `key` is what people call an item, not the whole key it is kept at.
fn is_a_name(ctx: &QueryCtx, program: &ProgramId, key: &[u8]) -> Result<bool, Error> {
    match key.ends_with(KEY_END) {
        true => Ok(false),
        false => Ok(whole_key(ctx, program, key)?.is_some()),
    }
}

pub(crate) fn effective_of(
    ctx: &QueryCtx,
    program: ProgramId,
    key: Vec<u8>,
) -> Result<Option<Policy>, Error> {
    match record(ctx, program.clone(), key.clone())? {
        Some(record) => effective(ctx, record.policy).map(Some),
        None if whole_key(ctx, &program, &key)?.is_some() => Err(no_item(ctx, &program, &key)?),
        None => Ok(None),
    }
}

pub(crate) fn policies(
    ctx: &QueryCtx,
    owner: &Party,
    page: &PageRequest,
) -> Result<PageResponse<Policy>, Error> {
    let owned = OWNED.range_of(ctx, &key(ctx, owner)?, page)?;
    owned.try_map(|(_, id)| {
        policy_of(ctx, id)?.ok_or_else(|| {
            corrupt(
                POLICIES.prefix(),
                &POLICIES.key(&id),
                "an owner lists a policy that is not kept",
            )
        })
    })
}

pub(crate) fn switched_into(
    ctx: &QueryCtx,
    id: PolicyId,
    page: &PageRequest,
) -> Result<PageRows<PolicyId>, Error> {
    if SWITCHES_NOTED.whole(ctx)? {
        let switched = SWITCHED.range_of(ctx, &id, page)?;
        return Ok(PageRows {
            items: switched.items.into_iter().map(|(_, from)| from).collect(),
            next: switched.next,
        });
    }
    let owned = policies(ctx, &policy(ctx, id)?.owner, page)?;
    let switched = owned
        .items
        .into_iter()
        .filter(|from| from.switched_to == Some(id));
    Ok(PageRows {
        items: switched.map(|from| from.id).collect(),
        next: owned.next,
    })
}

pub(crate) fn linked(
    ctx: &QueryCtx,
    id: PolicyId,
    page: &PageRequest,
) -> Result<PageResponse<Linked>, Error> {
    LINKED
        .range_of(ctx, &id, page)?
        .try_map(|(_, program, key)| {
            let program = current(ctx, &program)?;
            Ok(Linked { program, key })
        })
}

pub(crate) fn defaults(
    ctx: &QueryCtx,
    owner: &Party,
    page: &PageRequest,
) -> Result<PageResponse<ScopeDefault>, Error> {
    DEFAULTS
        .range_of(ctx, &key(ctx, owner)?, page)?
        .try_map(|((_, scope), policy)| {
            let scope = match abi::decode(&scope).map_err(error_from)? {
                Scope::Program(program) => Scope::Program(NAMES.now(ctx, &program)?),
                scope @ (Scope::Kind(_) | Scope::Global) => scope,
            };
            Ok(ScopeDefault { scope, policy })
        })
}

pub(crate) fn open(ctx: &QueryCtx, owner: &Party) -> Result<Option<PolicyId>, Error> {
    OPEN.get(ctx, &key(ctx, owner)?)
}

pub(crate) fn only_me_of(ctx: &QueryCtx, owner: &Party) -> Result<Option<PolicyId>, Error> {
    ONLY_ME_POLICIES.get(ctx, &key(ctx, owner)?)
}

/// Whose keys of its own a program says are: a new record for each, or the one that stood at another.
pub(crate) fn record_whose(ctx: &ExecCtx, items: Vec<Recorded>) -> Result<(), Error> {
    for Recorded { key, whose } in items {
        match whose {
            Whose::Of { owner, kind, rule } => {
                let item = Adopted {
                    key,
                    owner,
                    kind,
                    rule,
                };
                adopt(ctx, adopted_now(ctx, vec![item])?)?;
            }
            Whose::MovedFrom(from) => moved(ctx, from, key)?,
        }
    }
    Ok(())
}

pub(crate) fn adopt(ctx: &ExecCtx, items: Vec<Adopted>) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
    let itself = Party::Program(program.clone());
    for item in items {
        let at = (program.clone(), item.key);
        let stale = kept_at(ctx, &at)?;
        let kept = match &stale {
            Some(record) => !is(ctx, &itself, &record.owner)?,
            None => false,
        };
        if kept {
            continue;
        }
        let policy = match item.rule {
            Rule::Open => open_of(ctx, &item.owner)?,
            Rule::OwnerOnly => only_me(ctx, &item.owner)?,
            Rule::List {
                at: listed,
                write,
                by,
            } => converted(ctx, &program, listed, write, &by)?,
        };
        let record = Record {
            owner: item.owner,
            policy,
            kind: item.kind,
        };
        if stale.as_ref() == Some(&record) {
            continue;
        }
        let (program, key) = at.clone();
        if let Some(stale) = stale {
            LINKED.remove(ctx, &(stale.policy, program.clone(), key.clone()));
        }
        LINKED.insert(ctx, &(policy, program, key));
        RECORDS.put(ctx, &at, &record);
    }
    Ok(())
}

fn only_me(ctx: &ExecCtx, owner: &Party) -> Result<PolicyId, Error> {
    if let Some(id) = only_me_of(ctx, owner)? {
        return Ok(id);
    }
    let id = made(ctx, owner, ONLY_ME.into(), Writers::Owner)?;
    ONLY_ME_POLICIES.put(ctx, &key(ctx, owner)?, &id);
    Ok(id)
}

fn converted(
    ctx: &ExecCtx,
    program: &ProgramId,
    at: String,
    write: Writers,
    by: &Party,
) -> Result<PolicyId, Error> {
    let row = (NAMES.stored(ctx, program)?, at);
    if let Some(id) = CONVERTED.get(ctx, &row)? {
        return Ok(id);
    }
    let id = made(ctx, by, APPS_POLICY.into(), write)?;
    CONVERTED.put(ctx, &row, &id);
    Ok(id)
}

/// Earlier builds called a list's policy by the id its program ran under then and the program's own key for
/// the list. One that its owner has named since keeps that name.
pub(crate) fn name_lists(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
    let lists = CONVERTED.batch(ctx, after.as_deref(), 100)?;
    for ((program, at), id) in lists.rows {
        let Some(policy) = POLICIES.get(ctx, &id)? else {
            continue;
        };
        let before_the_key = policy.name.strip_suffix(&at);
        let Some(named) = before_the_key.and_then(|name| name.strip_suffix(": ")) else {
            continue;
        };
        if NAMES.stored(ctx, named)? == program {
            let name = APPS_POLICY.to_owned();
            POLICIES.put(ctx, &id, &Policy { name, ..policy });
        }
    }
    Ok(lists.next)
}

pub(crate) fn create_for(
    ctx: &ExecCtx,
    owner: Party,
    name: String,
    write: Writers,
) -> Result<(), Error> {
    acted_as(ctx, &owner, &me(ctx)?)?;
    let id = made(ctx, &owner, name, write)?;
    ctx.set_return_data(abi::encode(&id));
    Ok(())
}

fn acted_as(ctx: &ExecCtx, party: &Party, me: &Party) -> Result<(), Error> {
    if !exists(ctx, party)? {
        return Err(not_found(format!(
            "there is no {party}: read whose number it is first (identity's Find, or Groups for a team)"
        )));
    }
    if !acts_as(ctx, party, me)? {
        return Err(unauthorized(format!(
            "{me} does not act as {party}: it makes its own policies. {}",
            asked_to_sign(ctx, party, "this op")?
        )));
    }
    Ok(())
}

pub(crate) fn create_group(
    ctx: &ExecCtx,
    name: String,
    manager: Party,
    members: Vec<AccountNumber>,
) -> Result<(), Error> {
    me(ctx)?;
    managed_by(ctx, &manager)?;
    let id = NEXT_GROUP.update(ctx, |next| *next += 1)?;
    GROUPS.put(ctx, &id, &Group { id, name, manager });
    stamp_group(ctx, id)?;
    for account in members {
        member_added(ctx, id, account)?;
    }
    ctx.set_return_data(abi::encode(&id));
    Ok(())
}

fn managed_by(ctx: &QueryCtx, manager: &Party) -> Result<(), Error> {
    if let Party::Program(_) = manager {
        return Err(invalid(format!(
            "a group's manager is an account, a group or the validators' vote, not {manager}"
        )));
    }
    if !exists(ctx, manager)? {
        return Err(not_found(format!(
            "there is no {manager}: read whose number it is first (identity's Find, or Groups for a team)"
        )));
    }
    Ok(())
}

fn group(ctx: &QueryCtx, id: GroupId) -> Result<Group, Error> {
    GROUPS.get(ctx, &id)?.ok_or_else(|| {
        not_found(format!(
            "no group #{id}: Groups lists every one, by number and name"
        ))
    })
}

fn managed(ctx: &ExecCtx, id: GroupId, me: &Party) -> Result<Group, Error> {
    let group = group(ctx, id)?;
    if !acts_as(ctx, &group.manager, me)? {
        return Err(unauthorized(format!(
            "group {} (#{id}) is its manager's to change, {}. {}",
            group.name,
            group.manager,
            asked_to_sign(ctx, &group.manager, "this op")?
        )));
    }
    Ok(group)
}

pub(crate) fn amend_group(
    ctx: &ExecCtx,
    id: GroupId,
    name: Option<String>,
    manager: Option<Party>,
) -> Result<(), Error> {
    let group = managed(ctx, id, &me(ctx)?)?;
    let amended = Group {
        id,
        name: name.unwrap_or_else(|| group.name.clone()),
        manager: manager.unwrap_or_else(|| group.manager.clone()),
    };
    if amended == group {
        return Ok(());
    }
    managed_by(ctx, &amended.manager)?;
    GROUPS.put(ctx, &id, &amended);
    stamp_group(ctx, id)
}

pub(crate) fn set_members(
    ctx: &ExecCtx,
    id: GroupId,
    add: Vec<AccountNumber>,
    remove: Vec<AccountNumber>,
) -> Result<(), Error> {
    let me = me(ctx)?;
    let stands = group(ctx, id)?;
    let absent = |account: &AccountNumber| !in_group(ctx, id, *account);
    let not_members: Vec<AccountNumber> = remove.iter().copied().filter(absent).collect();
    if !not_members.is_empty() && !acts_as(ctx, &stands.manager, &me)? {
        let missing: Vec<Party> = not_members.into_iter().map(Party::Account).collect();
        return Err(invalid(format!(
            "group {} (#{id}) has no member {}, so taking that out changes nothing: Members lists who is in it",
            stands.name,
            called(ctx, &missing)?
        )));
    }
    managed(ctx, id, &me)?;
    ctx.set_return_data(abi::encode(&MembersSet { not_members }));
    let left = |account: &AccountNumber| {
        let member = in_group(ctx, id, *account);
        member && !add.contains(account)
    };
    let gone: Vec<AccountNumber> = remove.into_iter().filter(left).collect();
    let come: Vec<AccountNumber> = (add.iter().copied())
        .filter(|account| !in_group(ctx, id, *account))
        .collect();
    let unchanged = gone.is_empty() && come.is_empty();
    if unchanged {
        return Ok(());
    }
    for account in gone {
        MEMBERS.remove(ctx, &(id, account));
    }
    for account in come {
        member_added(ctx, id, account)?;
    }
    stamp_group(ctx, id)
}

fn member_added(ctx: &ExecCtx, id: GroupId, account: AccountNumber) -> Result<(), Error> {
    if !exists(ctx, &Party::Account(account))? {
        return Err(not_found(format!(
            "there is no account {account}: identity's Find finds one by its name"
        )));
    }
    MEMBERS.insert(ctx, &(id, account));
    Ok(())
}

pub(crate) fn name_owners(ctx: &ExecCtx, id: GroupId) -> Result<(), Error> {
    if me(ctx)? != Party::Vote {
        return Err(unauthorized(format!(
            "the group that owns this network is named by the validators' vote for the {} role. {}",
            role::OWNERSHIP,
            asked_to_sign(ctx, &Party::Vote, "that vote")?
        )));
    }
    group(ctx, id)?;
    OWNERS.put(ctx, &id);
    Ok(())
}

pub(crate) fn group_of(ctx: &QueryCtx, id: GroupId) -> Result<Option<Group>, Error> {
    GROUPS.get(ctx, &id)
}

pub(crate) fn groups(ctx: &QueryCtx, page: &PageRequest) -> Result<PageRows<Group>, Error> {
    Ok(GROUPS.range(ctx, page)?.map(|(_, group)| group).into())
}

/// A group and those of its accounts that are asked for.
pub(crate) fn group_with(
    ctx: &QueryCtx,
    of: WhichGroup,
    asked: WhichMembers,
) -> Result<Option<Grouped>, Error> {
    let id = match of {
        WhichGroup::Owners => OWNERS.get(ctx)?,
        WhichGroup::Number(id) => Some(id),
    };
    let held = id.map(|id| group_of(ctx, id)).transpose()?.flatten();
    let Some(Group { id, name, manager }) = held else {
        return Ok(None);
    };
    let members = match asked {
        WhichMembers::All(page) => members(ctx, id, &page)?.into(),
        WhichMembers::These(accounts) => {
            let theirs = accounts
                .into_iter()
                .filter(|account| in_group(ctx, id, *account));
            PageRows {
                items: theirs.collect(),
                next: None,
            }
        }
    };
    Ok(Some(Grouped {
        id,
        name,
        manager,
        members,
    }))
}

pub(crate) fn members(
    ctx: &QueryCtx,
    group: GroupId,
    page: &PageRequest,
) -> Result<PageResponse<AccountNumber>, Error> {
    Ok(MEMBERS
        .range_of(ctx, &group, page)?
        .map(|(_, account)| account))
}

pub(crate) fn admits_account(
    ctx: &QueryCtx,
    id: PolicyId,
    account: AccountNumber,
) -> Result<bool, Error> {
    if !POLICIES.has(ctx, &id) {
        return Ok(false);
    }
    let policy = effective(ctx, id)?;
    admits(ctx, &policy, &policy.owner, &Party::Account(account))
}

pub(crate) fn in_group(ctx: &QueryCtx, group: GroupId, account: AccountNumber) -> bool {
    MEMBERS.has(ctx, &(group, account))
}
