//! The rules: the guard's verdict on each run the kernel reports, and each owner's op, over the
//! program's tables (the ownership program is never guarded).
use ::program::kernel::error_from;
use ::program::{
    AccountNumber, Error, ExecCtx, Principal, ProgramId, QueryCtx, Range, Reply, already_exists,
    corrupt, invalid, not_found, unauthorized, wrong_state,
};
pub(crate) use ownership_contract::acting_account;

use abi::role;
use identity_contract as identity;
use identity_contract::account_of;
use ownership_contract::Guard;
use programs_contract::renames::ReadRenames as _;
use programs_contract::renames::Renames;
use store::{Item, Map, Mentions, PageRequest, PageResponse, Set};

use crate::{
    Adopted, DEFAULTS, GROUP_STAMPS, GROUPS, Group, GroupId, KeyEvent, LINKED, Linked, MEMBERS,
    ONLY_ME, ONLY_ME_POLICIES, OPEN, OPEN_POLICY, OWNED, POLICIES, POLICY_STAMPS, Party, Policy,
    PolicyId, RECORDS, Record, Rows, Rule, Scope, ScopeDefault, Writers,
};

pub(crate) const NEXT: Item<PolicyId> = Item::new("next");
pub(crate) const CONVERTED: Map<(ProgramId, String), PolicyId> = Map::new("converted/");
pub(crate) const FOLLOWS: Map<ProgramId, ProgramId> = Map::new("follows/");
pub(crate) const MOVED: Map<ProgramId, ProgramId> = Map::new("moved/");
pub(crate) const OFFERS: Set<(ProgramId, ProgramId)> = Set::new("offer/");
pub(crate) const NEXT_GROUP: Item<GroupId> = Item::new("next-group");
pub(crate) const EDITS: Item<u64> = Item::new("edits");
pub(crate) const OWNERS: Item<GroupId> = Item::new("owners");
// the programs told when a key of theirs is handed over, each with the bytes its messages open with
pub(crate) const WATCHERS: Map<ProgramId, Vec<u8>> = Map::new("watcher/");
// the policies a program owns or lists, and the defaults scoped to a program
pub(crate) const POLICY_NAMING: Mentions<PolicyId> =
    Mentions::new("named-policy/", "named-policy-walk");
pub(crate) const DEFAULT_NAMING: Mentions<(Vec<u8>, Vec<u8>)> =
    Mentions::new("named-default/", "named-default-walk");

fn policy_names(policy: &Policy) -> Vec<ProgramId> {
    let listed = match &policy.write {
        Writers::Listed(parties) => parties.as_slice(),
        Writers::Anyone | Writers::Owner => &[],
    };
    std::iter::once(&policy.owner)
        .chain(listed)
        .filter_map(|party| match party {
            Party::Program(program) => Some(program.clone()),
            Party::Account(_) | Party::Group(_) | Party::Vote => None,
        })
        .collect()
}

fn default_names(scope: &[u8]) -> Result<Vec<ProgramId>, Error> {
    Ok(match abi::decode::<Scope>(scope).map_err(error_from)? {
        Scope::Program(program) => vec![program],
        Scope::Kind(_) | Scope::Global => Vec::new(),
    })
}

fn keep_policy(ctx: &ExecCtx, policy: &Policy) -> Result<(), Error> {
    for program in policy_names(policy) {
        POLICY_NAMING.note(ctx, &program, &policy.id);
    }
    POLICIES.put(ctx, &policy.id, policy);
    POLICY_STAMPS.put(ctx, &policy.id, &next_edit(ctx)?);
    Ok(())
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

fn keep_default(ctx: &ExecCtx, at: &(Vec<u8>, Vec<u8>), id: PolicyId) -> Result<(), Error> {
    for program in default_names(&at.1)? {
        DEFAULT_NAMING.note(ctx, &program, at);
    }
    DEFAULTS.put(ctx, at, &id);
    Ok(())
}

pub(crate) fn init(ctx: &ExecCtx) -> Result<(), Error> {
    walk(ctx, u64::MAX)?;
    Ok(())
}

pub(crate) fn index_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    walk(ctx, limit)
}

pub(crate) fn index(ctx: &ExecCtx, limit: u64) -> Result<(), Error> {
    let answered = index_page(ctx, limit)?;
    ctx.set_return_data(abi::encode(&answered));
    Ok(())
}

fn walk(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    let policies =
        POLICY_NAMING.walk(ctx, &POLICIES, limit, |_, policy| Ok(policy_names(policy)))?;
    if !policies {
        return Ok(false);
    }
    DEFAULT_NAMING.walk(ctx, &DEFAULTS, limit, |(_, scope), _| default_names(scope))
}

fn key(party: &Party) -> Vec<u8> {
    abi::encode(party)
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
                    let kind = record.kind.as_deref().unwrap_or("key");
                    return Err(unauthorized(format!(
                        "{actor} may not write {}'s {kind} {}: its policy {} (#{}) is {}'s",
                        at.0,
                        design::preview(&at.1),
                        policy.name,
                        policy.id,
                        record.owner
                    )));
                }
                if !write.kept {
                    dropped.push((at, record));
                }
            }
            // no record and no claim: a shared key, or one from before the guard, whose owner is
            // the migration's to record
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
fn effective(ctx: &QueryCtx, id: PolicyId) -> Result<Policy, Error> {
    let mut policy = policy(ctx, id)?;
    while let Some(next) = policy.switched_to {
        policy = self::policy(ctx, next)?;
    }
    Ok(policy)
}

fn policy(ctx: &QueryCtx, id: PolicyId) -> Result<Policy, Error> {
    POLICIES
        .get(ctx, &id)?
        .ok_or_else(|| not_found(format!("no policy #{id}")))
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
        Party::Account(number) => {
            let identity = ctx.env().role(role::IDENTITY)?.clone();
            match ctx.query(
                identity.clone(),
                &identity::Query::Profile { number: *number },
            )? {
                identity::Reply::Profile(profile) => Ok(profile.is_some()),
                other => Err(::program::unexpected_reply(&identity, "Profile", &other)),
            }
        }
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
    for scope in scopes {
        if let Some(id) = DEFAULTS.get(ctx, &(key(owner), abi::encode(&scope)))? {
            return Ok(id);
        }
    }
    only_me(ctx, owner)
}

// The owner's open policy, made the first time it is needed (Q2: never edited or retired).
fn open_of(ctx: &ExecCtx, owner: &Party) -> Result<PolicyId, Error> {
    if let Some(id) = OPEN.get(ctx, &key(owner))? {
        return Ok(id);
    }
    let id = made(ctx, owner, OPEN_POLICY.into(), Writers::Anyone)?;
    OPEN.put(ctx, &key(owner), &id);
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
    OWNED.insert(ctx, &(key(owner), id));
    Ok(id)
}

fn is_built_in(ctx: &QueryCtx, policy: &Policy) -> Result<bool, Error> {
    let owner = key(&policy.owner);
    Ok(OPEN.get(ctx, &owner)? == Some(policy.id)
        || ONLY_ME_POLICIES.get(ctx, &owner)? == Some(policy.id))
}

// `id`, which `me` must own.
fn mine(ctx: &ExecCtx, id: PolicyId, me: &Party) -> Result<Policy, Error> {
    let policy = policy(ctx, id)?;
    if !acts_as(ctx, &policy.owner, me)? {
        return Err(unauthorized(format!(
            "policy {} (#{id}) is {}'s",
            policy.name, policy.owner
        )));
    }
    Ok(policy)
}

fn changeable(ctx: &ExecCtx, id: PolicyId, me: &Party) -> Result<Policy, Error> {
    let policy = mine(ctx, id, me)?;
    if is_built_in(ctx, &policy)? {
        return Err(wrong_state(format!(
            "#{id} is {}'s built-in policy {}, which never changes",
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

pub(crate) fn edit(ctx: &ExecCtx, id: PolicyId, name: String, write: Writers) -> Result<(), Error> {
    let policy = changeable(ctx, id, &me(ctx)?)?;
    keep_policy(
        ctx,
        &Policy {
            name,
            write,
            ..policy
        },
    )?;
    Ok(())
}

pub(crate) fn retire(ctx: &ExecCtx, id: PolicyId) -> Result<(), Error> {
    let policy = changeable(ctx, id, &me(ctx)?)?;
    if policy.retired {
        return Err(wrong_state(format!("#{id} is retired already")));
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
        return Err(wrong_state(format!(
            "#{from}'s items were switched to #{already}"
        )));
    }
    let target = mine(ctx, to, &me)?;
    if target.retired {
        return Err(wrong_state(format!("#{to} is retired")));
    }
    retired(ctx, policy, Some(to))
}

// Retires `policy` (and points it at `to`), dropping every default of its owner that names it.
fn retired(ctx: &ExecCtx, policy: Policy, to: Option<PolicyId>) -> Result<(), Error> {
    let owner = key(&policy.owner);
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
    let mut seen = std::collections::BTreeSet::from([now.clone()]);
    while let Some(to) = MOVED.get(ctx, &now)? {
        if !seen.insert(to.clone()) {
            break;
        }
        now = to;
    }
    Ok(now)
}

pub(crate) fn id_now(ctx: &QueryCtx, program: &ProgramId) -> Result<ProgramId, Error> {
    Ok(ctx.renames(ctx.env().height)?.id(program))
}

pub(crate) fn party_now(ctx: &QueryCtx, party: Party) -> Result<Party, Error> {
    match party {
        Party::Program(program) => Ok(Party::Program(id_now(ctx, &program)?)),
        Party::Account(_) | Party::Group(_) | Party::Vote => Ok(party),
    }
}

pub(crate) fn writers_now(ctx: &QueryCtx, write: Writers) -> Result<Writers, Error> {
    match write {
        Writers::Listed(parties) => {
            let now = parties.into_iter().map(|party| party_now(ctx, party));
            Ok(Writers::Listed(now.collect::<Result<_, _>>()?))
        }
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
    let mut seen = std::collections::BTreeSet::new();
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

fn owned_record(
    ctx: &ExecCtx,
    program: &ProgramId,
    key: &[u8],
    me: &Party,
) -> Result<Record, Error> {
    let at = (program.clone(), key.to_vec());
    let record = kept_at(ctx, &at)?
        .ok_or_else(|| not_found(format!("{program} keeps no owned {}", design::preview(key))))?;
    if !acts_as(ctx, &record.owner, me)? {
        return Err(unauthorized(format!(
            "{program}'s {} is {}'s",
            design::preview(key),
            record.owner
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
    let policy = policy(ctx, id)?;
    if policy.owner != record.owner {
        return Err(invalid(format!(
            "an item links to its owner's policies, and #{id} is {}'s",
            policy.owner
        )));
    }
    if policy.retired {
        return Err(wrong_state(format!("#{id} is retired")));
    }
    let relinked = Record {
        policy: id,
        ..record.clone()
    };
    record_replaced(ctx, (program, key), &record, &relinked);
    Ok(())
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
    let record = owned_record(ctx, &program, &key, &me(ctx)?)?;
    if !exists(ctx, &to)? {
        return Err(not_found(format!("there is no {to}")));
    }
    let handed = Record {
        policy: default_for(ctx, &to, record.kind.as_deref(), &program)?,
        owner: to,
        kind: record.kind.clone(),
    };
    record_replaced(ctx, (program.clone(), key.clone()), &record, &handed);
    tell(ctx, program, &KeyEvent::Transferred { key })
}

fn tell(ctx: &ExecCtx, program: ProgramId, event: &KeyEvent) -> Result<(), Error> {
    let Some(mut payload) = WATCHERS.get(ctx, &program)? else {
        return Ok(());
    };
    payload.extend(abi::encode(event));
    ctx.emit_raw(program, payload, Reply::Wanted);
    Ok(())
}

pub(crate) fn watch(ctx: &ExecCtx, deliver: Vec<u8>) -> Result<(), Error> {
    let program = itself(ctx)?;
    match deliver.is_empty() {
        true => WATCHERS.remove(ctx, &program),
        false => WATCHERS.put(ctx, &program, &deliver),
    }
    Ok(())
}

pub(crate) fn watching(ctx: &QueryCtx, program: &ProgramId) -> Result<Option<Vec<u8>>, Error> {
    WATCHERS.get(ctx, program)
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
    OFFERS.insert(ctx, &(from, to));
    Ok(())
}

pub(crate) fn withdraw(ctx: &ExecCtx, to: ProgramId) -> Result<(), Error> {
    let from = itself(ctx)?;
    OFFERS.remove(ctx, &(from, to));
    Ok(())
}

pub(crate) fn take(
    ctx: &ExecCtx,
    from: ProgramId,
    keys: Vec<(Vec<u8>, Vec<u8>)>,
) -> Result<(), Error> {
    let to = itself(ctx)?;
    let offered = OFFERS.has(ctx, &(from.clone(), to.clone()));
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
    let at = (key(&me), abi::encode(&scope));
    let Some(id) = id else {
        DEFAULTS.remove(ctx, &at);
        return Ok(());
    };
    let policy = mine(ctx, id, &me)?;
    if policy.retired {
        return Err(wrong_state(format!("#{id} is retired")));
    }
    keep_default(ctx, &at, id)
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    FOLLOWS.put(ctx, &to.to_owned(), &from.to_owned());
    MOVED.put(ctx, &from.to_owned(), &to.to_owned());
    if let Some(deliver) = WATCHERS.get(ctx, &from.to_owned())? {
        WATCHERS.remove(ctx, &from.to_owned());
        WATCHERS.put(ctx, &to.to_owned(), &deliver);
    }
    let renamed = Renames::of(from, to);
    for id in POLICY_NAMING.naming(ctx, from)? {
        let at = Some(POLICIES.key(&id));
        policies_renamed(
            ctx,
            &renamed,
            within(POLICIES.prefix_of(&()), at.clone(), at),
        )?;
        POLICY_NAMING.forget(ctx, from, &id);
    }
    for row in DEFAULT_NAMING.naming(ctx, from)? {
        let at = Some(DEFAULTS.key(&row));
        defaults_renamed(
            ctx,
            &renamed,
            within(DEFAULTS.prefix_of(&()), at.clone(), at),
        )?;
        DEFAULT_NAMING.forget(ctx, from, &row);
    }
    converted_renamed(ctx, &renamed, CONVERTED.prefix_of(&from.to_owned()))
}

pub(crate) fn migrate(ctx: &ExecCtx, height: u64, rows: Rows) -> Result<(), Error> {
    let renamed = ctx.renames(height)?;
    match rows {
        Rows::Records { first, last } => {
            let at = |at: (ProgramId, Vec<u8>)| RECORDS.key(&at);
            let range = within(RECORDS.prefix_of(&()), first.map(at), last.map(at));
            records_renamed(ctx, &renamed, range)
        }
        Rows::Policies { first, last } => {
            let at = |id: PolicyId| POLICIES.key(&id);
            let range = within(POLICIES.prefix_of(&()), first.map(at), last.map(at));
            policies_renamed(ctx, &renamed, range)
        }
        Rows::Defaults { first, last } => {
            let at =
                |(owner, scope): (Party, Scope)| DEFAULTS.key(&(key(&owner), abi::encode(&scope)));
            let range = within(DEFAULTS.prefix_of(&()), first.map(at), last.map(at));
            defaults_renamed(ctx, &renamed, range)
        }
        Rows::Converted { first, last } => {
            let at = |at: (ProgramId, String)| CONVERTED.key(&at);
            let range = within(CONVERTED.prefix_of(&()), first.map(at), last.map(at));
            converted_renamed(ctx, &renamed, range)
        }
    }
}

fn within(mut range: Range, first: Option<Vec<u8>>, last: Option<Vec<u8>>) -> Range {
    if let Some(first) = first {
        range.start = first;
    }
    if let Some(last) = last {
        range.end = Some([last, vec![0]].concat());
    }
    range
}

fn followed(renamed: &Renames, party: &Party) -> Party {
    match party {
        Party::Program(program) => Party::Program(renamed.id(program)),
        Party::Account(_) | Party::Group(_) | Party::Vote => party.clone(),
    }
}

fn records_renamed(ctx: &ExecCtx, renamed: &Renames, range: Range) -> Result<(), Error> {
    for ((program, item), record) in RECORDS.scan(ctx, range)? {
        let owner = followed(renamed, &record.owner);
        let to = renamed.id(&program);
        let unmoved = to == program && owner == record.owner;
        if unmoved {
            continue;
        }
        let policy = record.policy;
        let record = Record { owner, ..record };
        if to == program {
            RECORDS.put(ctx, &(program, item), &record);
            continue;
        }
        LINKED.remove(ctx, &(policy, program.clone(), item.clone()));
        RECORDS.remove(ctx, &(program, item.clone()));
        let at = (to, item);
        if let Some(claimed) = RECORDS.get(ctx, &at)? {
            LINKED.remove(ctx, &(claimed.policy, at.0.clone(), at.1.clone()));
        }
        LINKED.insert(ctx, &(policy, at.0.clone(), at.1.clone()));
        RECORDS.put(ctx, &at, &record);
    }
    Ok(())
}

fn policies_renamed(ctx: &ExecCtx, renamed: &Renames, range: Range) -> Result<(), Error> {
    for (id, policy) in POLICIES.scan(ctx, range)? {
        let owner = followed(renamed, &policy.owner);
        let write = match &policy.write {
            Writers::Listed(parties) => Writers::Listed(
                parties
                    .iter()
                    .map(|party| followed(renamed, party))
                    .collect(),
            ),
            Writers::Anyone | Writers::Owner => policy.write.clone(),
        };
        let unmoved = owner == policy.owner && write == policy.write;
        if unmoved {
            continue;
        }
        if owner != policy.owner {
            let (from, to) = (key(&policy.owner), key(&owner));
            OWNED.remove(ctx, &(from.clone(), id));
            OWNED.insert(ctx, &(to.clone(), id));
            for built_in in [OPEN, ONLY_ME_POLICIES] {
                if built_in.get(ctx, &from)? == Some(id) {
                    built_in.remove(ctx, &from);
                    if !built_in.has(ctx, &to) {
                        built_in.put(ctx, &to, &id);
                    }
                }
            }
        }
        keep_policy(
            ctx,
            &Policy {
                owner,
                write,
                ..policy
            },
        )?;
    }
    Ok(())
}

fn defaults_renamed(ctx: &ExecCtx, renamed: &Renames, range: Range) -> Result<(), Error> {
    for ((owner, scope), id) in DEFAULTS.scan(ctx, range)? {
        let Scope::Program(program) = abi::decode::<Scope>(&scope).map_err(error_from)? else {
            continue;
        };
        let Some(to) = renamed.moved(&program) else {
            continue;
        };
        DEFAULTS.remove(ctx, &(owner.clone(), scope.clone()));
        DEFAULT_NAMING.forget(ctx, &program, &(owner.clone(), scope));
        let at = (owner, abi::encode(&Scope::Program(to.clone())));
        if !DEFAULTS.has(ctx, &at) {
            keep_default(ctx, &at, id)?;
        }
    }
    Ok(())
}

fn converted_renamed(ctx: &ExecCtx, renamed: &Renames, range: Range) -> Result<(), Error> {
    for ((program, list), id) in CONVERTED.scan(ctx, range)? {
        let Some(to) = renamed.moved(&program) else {
            continue;
        };
        CONVERTED.remove(ctx, &(program, list.clone()));
        let row = (to.clone(), list);
        if !CONVERTED.has(ctx, &row) {
            CONVERTED.put(ctx, &row, &id);
        }
    }
    Ok(())
}

pub(crate) fn record(
    ctx: &QueryCtx,
    program: ProgramId,
    key: Vec<u8>,
) -> Result<Option<Record>, Error> {
    Ok(placed(ctx, &(program, key))?.map(|(_, record)| record))
}

pub(crate) fn effective_of(
    ctx: &QueryCtx,
    program: ProgramId,
    key: Vec<u8>,
) -> Result<Option<Policy>, Error> {
    record(ctx, program, key)?
        .map(|record| effective(ctx, record.policy))
        .transpose()
}

pub(crate) fn policy_of(ctx: &QueryCtx, id: PolicyId) -> Result<Option<Policy>, Error> {
    POLICIES.get(ctx, &id)
}

pub(crate) fn policies(
    ctx: &QueryCtx,
    owner: &Party,
    page: &PageRequest,
) -> Result<PageResponse<Policy>, Error> {
    OWNED.range_of(ctx, &key(owner), page)?.try_map(|(_, id)| {
        POLICIES.get(ctx, &id)?.ok_or_else(|| {
            corrupt(
                POLICIES.prefix(),
                &POLICIES.key(&id),
                "an owner lists a policy that is not kept",
            )
        })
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
        .range_of(ctx, &key(owner), page)?
        .try_map(|((_, scope), policy)| {
            let scope = abi::decode(&scope).map_err(error_from)?;
            Ok(ScopeDefault { scope, policy })
        })
}

pub(crate) fn open(ctx: &QueryCtx, owner: &Party) -> Result<Option<PolicyId>, Error> {
    OPEN.get(ctx, &key(owner))
}

pub(crate) fn only_me_of(ctx: &QueryCtx, owner: &Party) -> Result<Option<PolicyId>, Error> {
    ONLY_ME_POLICIES.get(ctx, &key(owner))
}

pub(crate) fn adopt(ctx: &ExecCtx, items: Vec<Adopted>) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
    let itself = Party::Program(program.clone());
    for item in items {
        let at = (program.clone(), item.key);
        let stale = kept_at(ctx, &at)?;
        let kept = match &stale {
            Some(record) => !adopts_again(ctx, &itself, record, &item.owner)?,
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

fn adopts_again(
    ctx: &QueryCtx,
    itself: &Party,
    record: &Record,
    owner: &Party,
) -> Result<bool, Error> {
    if is(ctx, itself, &record.owner)? {
        return Ok(true);
    }
    let left_open = OPEN.get(ctx, &key(&record.owner))? == Some(record.policy);
    Ok(left_open && record.owner == *owner)
}

fn only_me(ctx: &ExecCtx, owner: &Party) -> Result<PolicyId, Error> {
    if let Some(id) = ONLY_ME_POLICIES.get(ctx, &key(owner))? {
        return Ok(id);
    }
    let id = made(ctx, owner, ONLY_ME.into(), Writers::Owner)?;
    ONLY_ME_POLICIES.put(ctx, &key(owner), &id);
    Ok(id)
}

fn converted(
    ctx: &ExecCtx,
    program: &ProgramId,
    at: String,
    write: Writers,
    by: &Party,
) -> Result<PolicyId, Error> {
    let row = (program.clone(), at);
    if let Some(id) = CONVERTED.get(ctx, &row)? {
        return Ok(id);
    }
    let name = format!("{program} {} (as before)", row.1);
    let id = made(ctx, by, name, write)?;
    CONVERTED.put(ctx, &row, &id);
    Ok(id)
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

fn acted_as(ctx: &QueryCtx, party: &Party, me: &Party) -> Result<(), Error> {
    if !exists(ctx, party)? {
        return Err(not_found(format!("there is no {party}")));
    }
    if !acts_as(ctx, party, me)? {
        return Err(unauthorized(format!("{me} does not act as {party}")));
    }
    Ok(())
}

pub(crate) fn create_group(
    ctx: &ExecCtx,
    name: String,
    manager: Party,
    members: Vec<AccountNumber>,
) -> Result<(), Error> {
    manages_groups(&manager)?;
    acted_as(ctx, &manager, &me(ctx)?)?;
    let id = NEXT_GROUP.update(ctx, |next| *next += 1)?;
    GROUPS.put(ctx, &id, &Group { id, name, manager });
    stamp_group(ctx, id)?;
    for account in members {
        member_added(ctx, id, account)?;
    }
    ctx.set_return_data(abi::encode(&id));
    Ok(())
}

fn manages_groups(manager: &Party) -> Result<(), Error> {
    match manager {
        Party::Account(_) | Party::Group(_) | Party::Vote => Ok(()),
        Party::Program(_) => Err(invalid(format!(
            "a group's manager is an account, a group or the validators' vote, not {manager}"
        ))),
    }
}

fn group(ctx: &QueryCtx, id: GroupId) -> Result<Group, Error> {
    GROUPS
        .get(ctx, &id)?
        .ok_or_else(|| not_found(format!("no group #{id}")))
}

fn managed(ctx: &ExecCtx, id: GroupId, me: &Party) -> Result<Group, Error> {
    let group = group(ctx, id)?;
    if !acts_as(ctx, &group.manager, me)? {
        return Err(unauthorized(format!(
            "group {} (#{id}) is managed by {}",
            group.name, group.manager
        )));
    }
    Ok(group)
}

pub(crate) fn edit_group(
    ctx: &ExecCtx,
    id: GroupId,
    name: String,
    manager: Party,
) -> Result<(), Error> {
    let group = managed(ctx, id, &me(ctx)?)?;
    manages_groups(&manager)?;
    if !exists(ctx, &manager)? {
        return Err(not_found(format!("there is no {manager}")));
    }
    GROUPS.put(
        ctx,
        &id,
        &Group {
            name,
            manager,
            ..group
        },
    );
    stamp_group(ctx, id)
}

pub(crate) fn set_members(
    ctx: &ExecCtx,
    id: GroupId,
    add: Vec<AccountNumber>,
    remove: Vec<AccountNumber>,
) -> Result<(), Error> {
    managed(ctx, id, &me(ctx)?)?;
    for account in remove {
        MEMBERS.remove(ctx, &(id, account));
    }
    for account in add {
        member_added(ctx, id, account)?;
    }
    stamp_group(ctx, id)
}

fn member_added(ctx: &ExecCtx, id: GroupId, account: AccountNumber) -> Result<(), Error> {
    if !exists(ctx, &Party::Account(account))? {
        return Err(not_found(format!("there is no account {account}")));
    }
    MEMBERS.insert(ctx, &(id, account));
    Ok(())
}

pub(crate) fn name_owners(ctx: &ExecCtx, id: GroupId) -> Result<(), Error> {
    if me(ctx)? != Party::Vote {
        return Err(unauthorized(
            "the group that owns this network is named by the validators' vote",
        ));
    }
    group(ctx, id)?;
    OWNERS.put(ctx, &id);
    Ok(())
}

pub(crate) fn group_of(ctx: &QueryCtx, id: GroupId) -> Result<Option<Group>, Error> {
    GROUPS.get(ctx, &id)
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
