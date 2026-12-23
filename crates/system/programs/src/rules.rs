// The rules: the schedule folded at each block, then the ops and queries.
// A change is made by the validators' vote or by an account
// (`actor`); every cascade a change causes happens in its own op, after
// its last check, never at `fold`: `At(h)` reads `roster` unfolded, so a
// fold-time filter would make what the kernel runs disagree with the state.

use std::collections::{BTreeMap, BTreeSet};

use ::program::{AccountNumber, BlobId, Env, Principal, ProgramId, Roles};
use ::program::{
    Error, ExecCtx, QueryCtx, already_exists, decoded, invalid, not_found, unauthorized,
    unexpected_reply, wrong_state,
};
use store::{Item, KeyCodec, Map, PageRequest, PageResponse, Set};

use crate::{
    Asked, Built, Change, CodeSection, Entry, Founding, Genesis, Holder, Landed, NOTICE, Op,
    Provenance, Scheduled, SectionLayout, Sectioned, Source, View, as_handed, held_code, holds,
    role_bound, settled,
};
use programs_contract::tables::ROLES;

pub(crate) const PROGRAMS: Map<ProgramId, Entry> = Map::new("p/");
pub(crate) const VIEWS: Map<ProgramId, View> = Map::new("v/");
pub(crate) const HOOKS: Set<ProgramId> = Set::new("h/");
// Who holds each name that has a record: written by a name's first change (`schedule`), by
// genesis, and by `own`; a removal leaves it.
pub(crate) const OWNERS: Map<ProgramId, Holder> = Map::new("o/");
// Who holds each namespace that has a record: written by genesis and by `own_namespace`. A new
// name under a held namespace is made by its holder alone, and held by it.
pub(crate) const NAMESPACES: Map<String, Holder> = Map::new("ns/");
type At = (u64, ProgramId);
pub(crate) const SCHEDULE: Map<At, Change> = Map::new("s/");
pub(crate) const FOLDED: Item<u64> = Item::new("folded");
pub(crate) const BY: Map<At, AccountNumber> = Map::new("b/");
pub(crate) const RENAMED: Map<At, ProgramId> = Map::new("n/");
pub(crate) const ASKED: Map<At, Asked> = Map::new("a/");
pub(crate) const LANDED: Map<(u64, ProgramId), Landed> = Map::new("l/");

fn newest_first(height: u64) -> u64 {
    u64::MAX - height
}

pub(crate) fn init(ctx: &ExecCtx, genesis: Genesis) -> Result<(), Error> {
    let founding = match genesis.params.is_empty() {
        true => Founding::default(),
        false => decoded(crate::PROGRAM, "Founding", &genesis.params)?,
    };
    let programs = genesis.programs.iter().map(|entry| &entry.program);
    let mut named: BTreeSet<&String> = programs.collect();
    if let Some(twice) = genesis.blobs.iter().find(|view| !named.insert(&view.name)) {
        return Err(already_exists(format!(
            "the founding names {} twice: a view shares its name with no program and no other view",
            twice.name
        )));
    }
    for entry in genesis.programs {
        OWNERS.put(ctx, &entry.program, &Holder::Vote);
        PROGRAMS.put(ctx, &entry.program, &entry);
    }
    for stored in genesis.blobs {
        OWNERS.put(ctx, &stored.name, &Holder::Vote);
        let view = View {
            name: stored.name,
            view: stored.blob,
        };
        VIEWS.put(ctx, &view.name, &view);
    }
    for hook in genesis.hooks {
        HOOKS.insert(ctx, &hook);
    }
    for (role, program) in genesis.roles.iter() {
        ROLES.put(ctx, &role.to_owned(), program);
    }
    let holder = genesis
        .founder
        .map_or(Holder::Vote, |founder| Holder::Key(founder.key));
    for namespace in founding.namespaces {
        NAMESPACES.put(ctx, &namespace, &holder);
    }
    FOLDED.put(ctx, &0);
    Ok(())
}

fn actor(env: &Env, name: &str) -> Result<Option<AccountNumber>, Error> {
    if env.authority().is_ok() {
        return Ok(None);
    }
    let Some(account) = env.sender.as_ref().and_then(Principal::account) else {
        return Err(unauthorized(format!(
            "only an account, or the validators' vote, may change {name}"
        )));
    };
    Ok(Some(account))
}

fn fills_no_role(ctx: &QueryCtx, name: &str) -> Result<(), Error> {
    if role_bound(&roles_at(ctx, ctx.env().height)?, name) {
        return Err(unauthorized(format!(
            "{name} fills a role the kernel calls: its holder only sets its code, and only the validators' vote removes, renames or publishes it"
        )));
    }
    Ok(())
}

const ROLES_THAT_SEND_AS_OTHER_ACCOUNTS: [&str; 1] = [abi::role::CROSSPOND];

fn sends_as_other_accounts(ctx: &QueryCtx, name: &str) -> Result<bool, Error> {
    let roles = roles_at(ctx, ctx.env().height)?;
    let fills = |role: &&str| {
        roles
            .get(role)
            .is_some_and(|filled| filled.as_str() == name)
    };
    Ok(ROLES_THAT_SEND_AS_OTHER_ACCOUNTS.iter().any(fills))
}

fn the_votes_alone(name: &str) -> String {
    format!(
        "{name} fills a role that sends as other accounts: only the validators' vote changes it, and it stays the vote's"
    )
}

fn renamed_away(ctx: &QueryCtx, id: &str, height: u64) -> Result<bool, Error> {
    let landed = RENAMED
        .all(ctx)?
        .into_iter()
        .any(|((_, from), _)| from == id);
    let waiting = SCHEDULE.all(ctx)?.into_iter().any(|((at, from), change)| {
        from == id && at <= height && matches!(change, Change::Rename { .. })
    });
    Ok(landed || waiting)
}

// The holder of `name`: its record, else the vote's for a name that runs, is listed or has a
// change waiting (one from before records were kept), else none: the name is free.
pub(crate) fn holder_of(ctx: &QueryCtx, name: &str) -> Result<Option<Holder>, Error> {
    let key = name.to_owned();
    if let Some(holder) = OWNERS.get(ctx, &key)? {
        return settled(ctx, holder).map(Some);
    }
    let present = PROGRAMS.has(ctx, &key)
        || VIEWS.has(ctx, &key)
        || matching_change_waits(ctx, name, &[], |_| true)?;
    Ok(present.then_some(Holder::Vote))
}

fn belongs(name: &str, holder: &Holder) -> String {
    match holder {
        Holder::Vote => format!(
            "{name} belongs to the validators' vote: only the vote changes it, and only the vote hands it to an account (`Own`)"
        ),
        Holder::Account(account) => format!(
            "{name} belongs to account {account}: only account {account} or the validators' vote changes it, and either hands it on (`Own`)"
        ),
        Holder::Accounts(accounts) => {
            let listed: Vec<String> = accounts.iter().map(u64::to_string).collect();
            let listed = listed.join(", ");
            format!(
                "{name} belongs to accounts {listed}: only one of them or the validators' vote changes it, and any of them hands it on (`Own`)"
            )
        }
        Holder::Group(group) => format!(
            "{name} belongs to group #{group}: only an account the group lists (ownership `Members`) or the validators' vote changes it, and any of them hands it on (`Own`)"
        ),
        Holder::Key(_) => format!(
            "{name} belongs to the first account its holder's key makes or joins, and it has none yet: only the validators' vote changes it, and hands it on (`Own`)"
        ),
    }
}

fn namespace_holder(ctx: &QueryCtx, name: &str) -> Result<Option<Holder>, Error> {
    let Some((namespace, _)) = name.split_once('/') else {
        return Ok(None);
    };
    held_namespace(ctx, &namespace.to_owned())
}

pub(crate) fn held_namespace(ctx: &QueryCtx, namespace: &String) -> Result<Option<Holder>, Error> {
    NAMESPACES
        .get(ctx, namespace)?
        .map(|holder| settled(ctx, holder))
        .transpose()
}

// Whether `account` may change `name`: it holds it, or nobody does and its change claims it.
fn held_by(ctx: &QueryCtx, name: &str, account: AccountNumber) -> Result<(), Error> {
    let Some(holder) = holder_of(ctx, name)? else {
        return Ok(());
    };
    if holds(ctx, &holder, account)? {
        return Ok(());
    }
    Err(unauthorized(belongs(name, &holder)))
}

fn made_in_its_namespace(ctx: &QueryCtx, name: &str, account: AccountNumber) -> Result<(), Error> {
    if holder_of(ctx, name)?.is_some() {
        return Ok(());
    }
    let Some(holder) = namespace_holder(ctx, name)? else {
        return Ok(());
    };
    if holds(ctx, &holder, account)? {
        return Ok(());
    }
    let namespace = name
        .split_once('/')
        .map_or(name, |(namespace, _)| namespace);
    Err(unauthorized(format!(
        "{name} is a new name under {namespace}/, which only its holder makes: {}",
        belongs(&format!("{namespace}/"), &holder)
    )))
}

fn group_exists(ctx: &QueryCtx, group: ownership_contract::GroupId) -> Result<bool, Error> {
    let role = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let asked = ownership_contract::Query::Group { id: group };
    match ctx.query::<ownership_contract::Query, ownership_contract::Reply>(role.clone(), &asked)? {
        ownership_contract::Reply::Group(found) => Ok(found.is_some()),
        other => Err(unexpected_reply(&role, "Group", &other)),
    }
}

fn handable(ctx: &QueryCtx, name: &str, to: &Holder) -> Result<(), Error> {
    if *to == Holder::Accounts(Vec::new()) {
        return Err(invalid(format!(
            "a list of no accounts holds nothing: hand {name} to the validators' vote instead"
        )));
    }
    let names_a_missing_group = match to {
        Holder::Group(group) => !group_exists(ctx, *group)?,
        Holder::Vote | Holder::Account(_) | Holder::Accounts(_) | Holder::Key(_) => false,
    };
    if names_a_missing_group {
        return Err(not_found(format!(
            "ownership keeps no group for {name}'s holder {to:?}"
        )));
    }
    Ok(())
}

pub(crate) fn own_namespace(ctx: &ExecCtx, namespace: String, to: Holder) -> Result<(), Error> {
    let named = !namespace.is_empty() && !namespace.contains('/');
    if !named {
        return Err(invalid(format!(
            "{namespace:?} is no namespace: a namespace is the owner part of an owner/name id, with no /"
        )));
    }
    let shown = format!("{namespace}/");
    handable(ctx, &shown, &to)?;
    if let Some(account) = actor(&ctx.env(), &shown)? {
        let Some(holder) = held_namespace(ctx, &namespace)? else {
            return Err(unauthorized(format!(
                "nobody holds {shown}: only the validators' vote hands out a namespace nobody holds"
            )));
        };
        if !holds(ctx, &holder, account)? {
            return Err(unauthorized(belongs(&shown, &holder)));
        }
    }
    NAMESPACES.put(ctx, &namespace, &as_handed(ctx, to)?);
    Ok(())
}

pub(crate) fn own(ctx: &ExecCtx, program: ProgramId, to: Holder) -> Result<(), Error> {
    handable(ctx, &program, &to)?;
    let hands_it_to_an_account = to != Holder::Vote;
    let sends_as_others = sends_as_other_accounts(ctx, &program)?;
    let kept_by_the_vote_alone = hands_it_to_an_account && sends_as_others;
    if kept_by_the_vote_alone {
        return Err(unauthorized(the_votes_alone(&program)));
    }
    if let Some(account) = actor(&ctx.env(), &program)? {
        let Some(holder) = holder_of(ctx, &program)? else {
            return Err(not_found(format!(
                "nobody holds {program}: the first account to set it holds it"
            )));
        };
        if !holds(ctx, &holder, account)? {
            return Err(unauthorized(belongs(&program, &holder)));
        }
    }
    OWNERS.put(ctx, &program, &as_handed(ctx, to)?);
    Ok(())
}

fn by_account(ctx: &QueryCtx, scheduled: &Scheduled, account: AccountNumber) -> Result<(), Error> {
    let name = scheduled.change.program();
    if matches!(scheduled.change, Change::SetHook(_) | Change::RemoveHook(_)) {
        return Err(unauthorized(format!(
            "only the validators' vote sets or removes a hook, as on {name}"
        )));
    }
    if sends_as_other_accounts(ctx, name)? {
        return Err(unauthorized(the_votes_alone(name)));
    }
    let declares = matches!(&scheduled.change, Change::Publish { roles, .. } if !roles.is_empty());
    if declares {
        return Err(unauthorized(format!(
            "only the validators' vote publishes {name} to fill a role"
        )));
    }
    let sets_code_alone = matches!(scheduled.change, Change::Set(_));
    if !sets_code_alone {
        fills_no_role(ctx, name)?;
    }
    held_by(ctx, name, account)?;
    if let Some(landing) = scheduled.change.lands() {
        made_in_its_namespace(ctx, landing, account)?;
    }
    let earliest = ctx.env().height.checked_add(NOTICE);
    if earliest.is_none_or(|earliest| scheduled.height < earliest) {
        let min = earliest.map_or_else(|| "past the last".into(), |h| h.to_string());
        return Err(invalid(format!(
            "a change by an account lands at least {NOTICE} blocks after the block that carries it: at block {min} or later"
        )));
    }
    if let Some(height) = pending_vote_height(ctx, name)? {
        return Err(wrong_state(format!(
            "the validators' vote changes {name} at {height}: wait until it lands or is cancelled"
        )));
    }
    let frees: Option<fn(&Change) -> bool> = match scheduled.change {
        Change::Set(_) | Change::Publish { .. } => {
            Some(|change| matches!(change, Change::RemoveView(_)))
        }
        Change::SetView(_) => Some(|change| matches!(change, Change::Remove(_))),
        _ => None,
    };
    if let Some(frees) = frees
        && matching_change_waits(ctx, name, &[], frees)?
    {
        return Err(wrong_state(format!(
            "{name} is held until an account's removal lands: wait, or cancel it"
        )));
    }
    Ok(())
}

fn pending_vote_height(ctx: &QueryCtx, name: &str) -> Result<Option<u64>, Error> {
    Ok(SCHEDULE
        .all(ctx)?
        .into_iter()
        .map(|(key, _)| key)
        .find(|key| key.1 == name && !BY.has(ctx, key))
        .map(|key| key.0))
}

fn schedule(ctx: &ExecCtx, scheduled: Scheduled) -> Result<(), Error> {
    let env = ctx.env();
    let by = actor(&env, scheduled.change.program())?;
    let changes = match by {
        Some(account) => {
            by_account(ctx, &scheduled, account)?;
            Vec::new()
        }
        None => overruled(ctx, scheduled.change.program())?,
    };
    let in_the_future = scheduled.height > env.height;
    if !in_the_future {
        return Err(invalid(format!(
            "a change lands at a later block than {}",
            env.height
        )));
    }
    if let Some(code) = scheduled.change.code() {
        held_code(ctx, code)?;
        runs_at(ctx, code, scheduled.height)?;
    }
    let name = scheduled.change.program();
    let landing = scheduled.change.lands();
    if let Some(id) = landing.filter(|id| !::program::is_id(id)) {
        return Err(invalid(format!(
            "{id:?} is not a program id: a name or owner/name, each name 1..=64 of [a-z0-9_-]"
        )));
    }
    if let Some(id) = landing.filter(|id| ::program::abi::owned_by_the_kernel(id)) {
        return Err(invalid(format!(
            "{id} is under the kernel's owner {}/, whose names are the kernel's own namespaces",
            ::program::abi::KERNEL_OWNER
        )));
    }
    if let Some(id) = landing
        && renamed_away(ctx, id, scheduled.height)?
    {
        return Err(already_exists(format!(
            "a rename moved {id} to another id, and an id a rename moved away from stays retired: choose a new id"
        )));
    }
    let free = match landing {
        Some(id) => holder_of(ctx, id)?.is_none(),
        None => false,
    };
    let names_no_owner = landing.is_some_and(|id| !id.contains('/'));
    let a_new_id_without_its_owner = free && names_no_owner;
    if a_new_id_without_its_owner {
        let id = landing.unwrap_or_default();
        return Err(invalid(format!(
            "{id} is a new id, and a new id names its owner: <owner>/{id}"
        )));
    }
    if let Change::Publish { roles, .. } = &scheduled.change {
        declarable(roles)?;
    }
    let before = roster(ctx, scheduled.height, &changes)?;
    let mut after = before.clone();
    apply(&mut after, scheduled.change.clone());
    fillable(&after)?;
    protocols_grow(ctx, &before, &after)?;
    if let Some(id) = landing.filter(|id| !lists(&before, id)) {
        let renamed_from = match &scheduled.change {
            Change::Rename { from, .. } => Some(from.as_str()),
            _ => None,
        };
        let clash = slug_clash(ctx, id, renamed_from, &after)?;
        if let Some(other) = clash {
            return Err(already_exists(format!(
                "{id} writes as {:?} in a channel id, as {other} does: choose an id no other id writes the same",
                ::program::slug(id)
            )));
        }
    }
    let Roster {
        programs,
        views,
        hooks,
        ..
    } = before;
    let gone = by.is_none()
        && matches!(scheduled.change, Change::Remove(_) | Change::RemoveView(_))
        && !programs.contains_key(name)
        && !views.contains_key(name);
    let listed = programs.contains_key(name) || views.contains_key(name);
    let clash = match &scheduled.change {
        Change::Set(_) | Change::Publish { .. } => {
            views.contains_key(name)
                || matching_change_waits(ctx, name, &changes, |c| matches!(c, Change::SetView(_)))?
        }
        Change::SetView(_) => {
            programs.contains_key(name)
                || matching_change_waits(ctx, name, &changes, |c| {
                    matches!(c, Change::Set(_) | Change::Publish { .. })
                })?
        }
        Change::Rename { .. } if !listed => {
            return Err(not_found(format!(
                "no program or view {name} is listed at {}",
                scheduled.height
            )));
        }
        Change::Rename { to, .. } => {
            let landing_on_it = SCHEDULE.all(ctx)?.into_iter().any(|(at, change)| {
                !changes.contains(&at) && (at.1 == *to || change.lands() == Some(to.as_str()))
            });
            let occupied = programs.contains_key(to) || views.contains_key(to) || landing_on_it;
            if occupied {
                return Err(already_exists(format!(
                    "{to} is listed or has a change waiting: a rename lands on an id nothing takes"
                )));
            }
            if let Some(account) = by {
                held_by(ctx, to, account)?;
            }
            false
        }
        _ if gone => false,
        Change::Remove(_) | Change::SetHook(_) if !programs.contains_key(name) => {
            return Err(not_found(format!(
                "no program {name} runs at {}",
                scheduled.height
            )));
        }
        Change::RemoveView(_) if !views.contains_key(name) => {
            return Err(not_found(format!(
                "no view {name} is listed at {}",
                scheduled.height
            )));
        }
        Change::RemoveHook(_) if !hooks.contains(name) => {
            return Err(not_found(format!(
                "{name} is no hook at {}",
                scheduled.height
            )));
        }
        Change::Remove(_) | Change::RemoveView(_) | Change::SetHook(_) | Change::RemoveHook(_) => {
            false
        }
    };
    if clash {
        return Err(already_exists(format!(
            "{name} already names a program or a view: choose a different name or change the existing entry"
        )));
    }
    let unhooks = matches!(scheduled.change, Change::Remove(_)) && hooks.contains(name);
    if by.is_some() && unhooks {
        return Err(unauthorized(format!(
            "{name} is a hook at {}: only the validators' vote removes it",
            scheduled.height
        )));
    }
    let key = (scheduled.height, scheduled.change.program().to_owned());
    if !gone && SCHEDULE.has(ctx, &key) && !changes.contains(&key) {
        return Err(already_exists(format!(
            "{} already changes at {}",
            key.1, key.0
        )));
    }
    changes
        .iter()
        .for_each(|at| remove_change_and_maker(ctx, at));
    if gone {
        return Ok(());
    }
    if !OWNERS.has(ctx, &key.1) {
        let claimed = match by {
            Some(account) => namespace_holder(ctx, &key.1)?.unwrap_or(Holder::Account(account)),
            None => Holder::Vote,
        };
        OWNERS.put(ctx, &key.1, &claimed);
    }
    if let Change::Rename { to, .. } = &scheduled.change {
        let holder = holder_of(ctx, &key.1)?.unwrap_or(Holder::Vote);
        OWNERS.put(ctx, to, &holder);
    }
    SCHEDULE.put(ctx, &key, &scheduled.change);
    if let Some(account) = by {
        BY.put(ctx, &key, &account);
    }
    let asked = Asked {
        height: env.height,
        time: env.time,
    };
    ASKED.put(ctx, &key, &asked);
    book_fold(ctx, key.0)
}

fn book_fold(ctx: &ExecCtx, height: u64) -> Result<(), Error> {
    let scheduler = ctx.env().role(abi::role::SCHEDULER)?.clone();
    let fold = scheduler_contract::Op::Schedule {
        height,
        target: ctx.env().program.clone(),
        payload: abi::encode(&Op::Fold),
    };
    ctx.emit(scheduler, &fold, ::program::Reply::None);
    Ok(())
}

fn code_under(roster: &Roster, name: &str) -> Option<BlobId> {
    let program = roster.programs.get(name).map(|entry| entry.code);
    program.or_else(|| roster.views.get(name).map(|view| view.view))
}

fn named(code: Option<BlobId>) -> String {
    code.map_or_else(|| "nothing".into(), |code| format!("code {code:?}"))
}

pub(crate) fn found_under(
    ctx: &ExecCtx,
    scheduled: &Scheduled,
) -> Result<[Option<BlobId>; 2], Error> {
    let name = scheduled.change.program();
    let overruled = match actor(&ctx.env(), name)? {
        Some(_) => Vec::new(),
        None => overruled(ctx, name)?,
    };
    let before = code_under(&roster(ctx, scheduled.height, &overruled)?, name);
    let mut last = stored(ctx)?;
    let waiting = SCHEDULE.all(ctx)?.into_iter();
    for (_, change) in waiting.filter(|(at, _)| !overruled.contains(at)) {
        apply(&mut last, change);
    }
    Ok([before, code_under(&last, name)])
}

pub(crate) fn schedule_over(
    ctx: &ExecCtx,
    scheduled: Scheduled,
    expected: Option<BlobId>,
) -> Result<(), Error> {
    let [before, after] = found_under(ctx, &scheduled)?;
    let name = scheduled.change.program();
    let found = [
        (before, format!("just before block {}", scheduled.height)),
        (
            after,
            "once every change waiting for it has landed".to_owned(),
        ),
    ];
    if let Some((code, when)) = found.into_iter().find(|(code, _)| *code != expected) {
        return Err(wrong_state(format!(
            "{name} has {} {when}, not the expected {}: read Program and Scheduled again",
            named(code),
            named(expected)
        )));
    }
    schedule(ctx, scheduled)
}

pub(crate) fn schedule_over_in(
    ctx: &ExecCtx,
    blocks: u64,
    change: Change,
    expected: Option<BlobId>,
) -> Result<(), Error> {
    let now = ctx.env().height;
    let Some(height) = now.checked_add(blocks) else {
        return Err(invalid(format!(
            "in {blocks} blocks from {now} is past the last block"
        )));
    };
    schedule_over(ctx, Scheduled { height, change }, expected)
}

fn overruled(ctx: &QueryCtx, name: &str) -> Result<Vec<At>, Error> {
    Ok(BY
        .all(ctx)?
        .into_iter()
        .map(|(at, _)| at)
        .filter(|at| at.1 == name)
        .collect())
}

fn remove_change_and_maker(ctx: &ExecCtx, at: &At) {
    SCHEDULE.remove(ctx, at);
    BY.remove(ctx, at);
    ASKED.remove(ctx, at);
}

pub(crate) fn cancel(ctx: &ExecCtx, height: u64, program: ProgramId) -> Result<(), Error> {
    let by = actor(&ctx.env(), &program)?;
    let key = (height, program);
    let Some(change) = SCHEDULE.get(ctx, &key)? else {
        if by.is_none() {
            return Ok(());
        }
        return Err(not_found(format!("{} does not change at {height}", key.1)));
    };
    if by.is_some() && !BY.has(ctx, &key) {
        return Err(unauthorized(format!(
            "the validators' vote changes {} at {height}: only the vote cancels it",
            key.1
        )));
    }
    if let Some(account) = by {
        held_by(ctx, &key.1, account)?;
    }
    // A removal cancelled keeps its name held, which a pending set of the
    // other kind may since have claimed.
    let reinstated: Option<fn(&Change) -> bool> = match change {
        Change::Remove(_) => Some(|change| matches!(change, Change::SetView(_))),
        Change::RemoveView(_) => {
            Some(|change| matches!(change, Change::Set(_) | Change::Publish { .. }))
        }
        Change::Set(_)
        | Change::SetView(_)
        | Change::SetHook(_)
        | Change::RemoveHook(_)
        | Change::Publish { .. }
        | Change::Rename { .. } => None,
    };
    if let Some(other) = reinstated
        && matching_change_waits(ctx, &key.1, &[], other)?
    {
        return Err(already_exists(format!(
            "{} is claimed by a pending change of the other kind: wait for or cancel the pending change before reusing the name",
            key.1
        )));
    }
    remove_change_and_maker(ctx, &key);
    Ok(())
}

pub(crate) fn fold(ctx: &ExecCtx, height: u64) -> Result<(), Error> {
    let folded = FOLDED.get(ctx)?.unwrap_or(0);
    let nothing_new = folded >= height;
    if nothing_new {
        return Ok(());
    }
    let due = due(ctx, height)?;
    if due.is_empty() {
        FOLDED.put(ctx, &height);
        return Ok(());
    }
    let before = stored(ctx)?;
    let mut after = before.clone();
    let mut stopped = Vec::new();
    for (key, change) in due {
        match &change {
            Change::Rename { to, .. } => RENAMED.put(ctx, &key, to),
            Change::Remove(program) => stopped.push(program.clone()),
            _ => {}
        }
        let landed = landed(ctx, &key, &change, &after)?;
        LANDED.put(ctx, &(newest_first(key.0), key.1.clone()), &landed);
        apply(&mut after, change);
        remove_change_and_maker(ctx, &key);
    }
    write(ctx, &before, &after);
    FOLDED.put(ctx, &height);
    for program in stopped {
        tell_awaits(ctx, program);
    }
    Ok(())
}

fn tell_awaits(ctx: &ExecCtx, program: ProgramId) {
    if let Ok(awaits) = ctx.env().role(abi::role::AWAITS) {
        let stopped = awaits_contract::Op::Stopped { program };
        ctx.emit(awaits.clone(), &stopped, ::program::Reply::Wanted);
    }
}

fn landed(ctx: &ExecCtx, at: &At, change: &Change, before: &Roster) -> Result<Landed, Error> {
    let code = change.code();
    Ok(Landed {
        height: at.0,
        time: ctx.env().time,
        program: at.1.clone(),
        change: change.clone(),
        before: code_under(before, &at.1),
        by: BY.get(ctx, at)?,
        asked: ASKED.get(ctx, at)?,
        source: code.map(|code| provenance(ctx, code)),
    })
}

pub(crate) fn landed_page(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<Landed>, Error> {
    Ok(LANDED.range(ctx, page)?.map(|(_, landed)| landed))
}

fn write(ctx: &ExecCtx, before: &Roster, after: &Roster) {
    write_map(ctx, PROGRAMS, &before.programs, &after.programs);
    write_map(ctx, VIEWS, &before.views, &after.views);
    write_map(ctx, ROLES, &before.roles, &after.roles);
    before
        .hooks
        .difference(&after.hooks)
        .for_each(|hook| HOOKS.remove(ctx, hook));
    after
        .hooks
        .difference(&before.hooks)
        .for_each(|hook| HOOKS.insert(ctx, hook));
}

fn write_map<K, V>(ctx: &ExecCtx, table: Map<K, V>, before: &BTreeMap<K, V>, after: &BTreeMap<K, V>)
where
    K: KeyCodec + Ord,
    V: borsh::BorshSerialize + borsh::BorshDeserialize + PartialEq,
{
    before
        .keys()
        .filter(|key| !after.contains_key(*key))
        .for_each(|key| table.remove(ctx, key));
    after
        .iter()
        .filter(|(key, value)| before.get(*key) != Some(*value))
        .for_each(|(key, value)| table.put(ctx, key, value));
}

fn declarable(roles: &[String]) -> Result<(), Error> {
    let named = roles.iter().find(|role| !::program::is_id(role));
    if let Some(role) = named {
        return Err(invalid(format!(
            "{role:?} is not a role name: a name, or a namespace and a name (crosspond/release), each 1..=64 of [a-z0-9_-]"
        )));
    }
    let unique: BTreeSet<&String> = roles.iter().collect();
    if unique.len() != roles.len() {
        return Err(invalid("a change declares each role once"));
    }
    Ok(())
}

fn protocols_grow(ctx: &QueryCtx, before: &Roster, after: &Roster) -> Result<(), Error> {
    for (role, program) in &before.roles {
        if !::program::crosspond::is_protocol_role(role) {
            continue;
        }
        let was = before.programs.get(program).map(|entry| entry.code);
        let is = after
            .roles
            .get(role)
            .and_then(|filler| after.programs.get(filler))
            .map(|entry| entry.code);
        let (Some(was), Some(is)) = (was, is) else {
            continue;
        };
        if was == is {
            continue;
        }
        let spoke = spoken_by(ctx, was, role)?;
        let speaks = spoken_by(ctx, is, role)?;
        if !speaks.starts_with(&spoke) {
            return Err(invalid(format!(
                "the change leaves {role} speaking {} versions that do not begin with the {} it speaks now: a protocol role's versions only grow, since another network may send any of them",
                speaks.len(),
                spoke.len()
            )));
        }
    }
    Ok(())
}

fn spoken_by(
    ctx: &QueryCtx,
    code: BlobId,
    role: &str,
) -> Result<Vec<::program::crosspond::Version>, Error> {
    use ::program::crosspond::{SECTION, Spoken, versions_in};
    let Some(section) = ::program::section::read(ctx, code, SECTION)? else {
        return Ok(Vec::new());
    };
    let spoken: Spoken = abi::decode(&section).map_err(::program::kernel::error_from)?;
    Ok(versions_in(spoken, role))
}

fn runs_at(ctx: &QueryCtx, code: BlobId, height: u64) -> Result<(), Error> {
    use ::program::since::SECTION;
    let Some(section) = ::program::section::read(ctx, code, SECTION)? else {
        return Ok(());
    };
    let needed: u64 = abi::decode(&section).map_err(::program::kernel::error_from)?;
    let validators = ctx.env().role(abi::role::VALIDATORS)?.clone();
    let asked = valset_contract::Query::ProtocolAt { height };
    let answered: valset_contract::Reply = ctx.query(&validators, &asked)?;
    let valset_contract::Reply::ProtocolAt(active) = answered else {
        return Err(unexpected_reply(&validators, "ProtocolAt", &answered));
    };
    let running = active.map_or(abi::began::FIRST, |active| active.version);
    if running < needed {
        return Err(wrong_state(format!(
            "this code needs protocol {needed}, and block {height} runs protocol {running}: the validators vote protocol {needed} first"
        )));
    }
    Ok(())
}

fn fillable(roster: &Roster) -> Result<(), Error> {
    if let Some(role) = table(&roster.roles).unfilled() {
        return Err(invalid(format!(
            "the change leaves the {role} role, which the kernel calls, unfilled: assign a running program to that role"
        )));
    }
    let unlisted = roster
        .roles
        .iter()
        .find(|(_, program)| !roster.programs.contains_key(*program));
    if let Some((role, program)) = unlisted {
        return Err(invalid(format!(
            "the {role} role names {program}, which no entry runs: publish that program or choose a running program for the role"
        )));
    }
    Ok(())
}

fn table(roles: &BTreeMap<String, ProgramId>) -> Roles {
    roles
        .iter()
        .map(|(role, program)| (role.clone(), program.clone()))
        .collect()
}

pub(crate) fn roles_at(ctx: &QueryCtx, height: u64) -> Result<Roles, Error> {
    Listed::at(ctx, height)?.roles(ctx)
}

pub(crate) fn to_land(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<(At, Change)>, Error> {
    let table = SCHEDULE.key(&());
    let listing = page.listing(ctx, table.clone())?;
    let mut scan = listing.scan_ahead(&table);
    let unlanded = SCHEDULE.key(&ctx.env().height.saturating_add(1));
    scan.start = scan.start.max(unlanded);
    let rows = SCHEDULE.scan(ctx, scan)?;
    Ok(listing.reply(rows.into_iter().map(|row| (SCHEDULE.key(&row.0), row))))
}

fn due(ctx: &QueryCtx, height: u64) -> Result<Vec<(At, Change)>, Error> {
    SCHEDULE.scan(ctx, SCHEDULE.below(&(height + 1)))
}

pub(crate) fn lands(ctx: &QueryCtx, height: u64) -> Result<Option<u64>, Error> {
    let mut first = SCHEDULE.prefix_of(&()).limit(1);
    first.start = SCHEDULE.key(&height);
    let rows = SCHEDULE.scan(ctx, first)?;
    Ok(rows.into_iter().next().map(|((landing, _), _)| landing))
}

pub(crate) fn at(ctx: &QueryCtx, height: u64) -> Result<Vec<Entry>, Error> {
    Listed::at(ctx, height)?.programs(ctx)
}

pub(crate) fn sources(ctx: &QueryCtx, height: u64) -> Result<Vec<Built>, Error> {
    let built = at(ctx, height)?.into_iter().map(|entry| Built {
        source: provenance(ctx, entry.code),
        program: entry.program,
        code: entry.code,
    });
    Ok(built.collect())
}

fn provenance(ctx: &QueryCtx, code: BlobId) -> Provenance {
    use ::program::source::SECTION;
    match ::program::section::read(ctx, code, SECTION) {
        Ok(Some(section)) => match abi::decode::<Source>(&section) {
            Ok(source) => Provenance::Commit(source),
            Err(_) => {
                Provenance::Unread(format!("its {SECTION} section is no repository and commit"))
            }
        },
        Ok(None) => Provenance::Unstamped,
        Err(error) => Provenance::Unread(error.message),
    }
}

pub(crate) fn sections(
    ctx: &QueryCtx,
    height: u64,
    page: &PageRequest,
) -> Result<PageResponse<Sectioned>, Error> {
    let listing = page.listing(ctx, b"sections".to_vec())?;
    let entries = listing.reply(
        at(ctx, height)?
            .into_iter()
            .map(|entry| (entry.program.as_bytes().to_vec(), entry)),
    );
    let items = entries
        .items
        .into_iter()
        .map(|entry| Sectioned {
            layout: section_layout(ctx, entry.code),
            program: entry.program,
            code: entry.code,
        })
        .collect();
    Ok(PageResponse {
        height: entries.height,
        items,
        next: entries.next,
    })
}

fn section_layout(ctx: &QueryCtx, code: BlobId) -> SectionLayout {
    match ::program::section::list(ctx, code) {
        Ok(Some(customs)) => SectionLayout::Module(
            customs
                .into_iter()
                .map(|custom| CodeSection {
                    name: custom.name,
                    offset: custom.offset,
                    len: custom.len,
                })
                .collect(),
        ),
        Ok(None) => SectionLayout::NoModule,
        Err(error) => SectionLayout::Unread(error.message),
    }
}

pub(crate) fn views_at(ctx: &QueryCtx, height: u64) -> Result<Vec<View>, Error> {
    Listed::at(ctx, height)?.views(ctx)
}

pub(crate) fn hooks_at(ctx: &QueryCtx, height: u64) -> Result<Vec<ProgramId>, Error> {
    Listed::at(ctx, height)?.hooks(ctx)
}

#[derive(Clone)]
pub(crate) struct Roster {
    pub(crate) programs: BTreeMap<ProgramId, Entry>,
    pub(crate) views: BTreeMap<ProgramId, View>,
    pub(crate) hooks: BTreeSet<ProgramId>,
    pub(crate) roles: BTreeMap<String, ProgramId>,
}

fn stored(ctx: &QueryCtx) -> Result<Roster, Error> {
    Ok(Roster {
        programs: PROGRAMS.all(ctx)?.into_iter().collect(),
        views: VIEWS.all(ctx)?.into_iter().collect(),
        hooks: HOOKS.all(ctx)?.into_iter().collect(),
        roles: ROLES.all(ctx)?.into_iter().collect(),
    })
}

fn apply(roster: &mut Roster, change: Change) {
    match change {
        Change::Set(entry) => {
            roster.programs.insert(entry.program.clone(), entry);
        }
        Change::Publish { entry, roles } => {
            let program = entry.program.clone();
            roster.roles.retain(|_, filled| *filled != program);
            for role in roles {
                roster.roles.insert(role, program.clone());
            }
            roster.programs.insert(program, entry);
        }
        Change::Remove(program) => {
            roster.programs.remove(&program);
            roster.hooks.remove(&program);
            roster.roles.retain(|_, filled| *filled != program);
        }
        Change::SetView(view) => {
            roster.views.insert(view.name.clone(), view);
        }
        Change::RemoveView(name) => {
            roster.views.remove(&name);
        }
        Change::SetHook(program) => {
            if roster.programs.contains_key(&program) {
                roster.hooks.insert(program);
            }
        }
        Change::RemoveHook(program) => {
            roster.hooks.remove(&program);
        }
        Change::Rename { from, to } => {
            if let Some(mut entry) = roster.programs.remove(&from) {
                entry.program = to.clone();
                roster.programs.entry(to.clone()).or_insert(entry);
            }
            if let Some(mut view) = roster.views.remove(&from) {
                view.name = to.clone();
                roster.views.entry(to.clone()).or_insert(view);
            }
            if roster.hooks.remove(&from) {
                roster.hooks.insert(to.clone());
            }
            let bound = roster.roles.values_mut();
            for filled in bound.filter(|filled| **filled == from) {
                *filled = to.clone();
            }
        }
    }
}

fn applied(ctx: &QueryCtx, due: impl IntoIterator<Item = (At, Change)>) -> Result<Roster, Error> {
    let mut roster = stored(ctx)?;
    for (_, change) in due {
        apply(&mut roster, change);
    }
    Ok(roster)
}

pub(crate) fn roster(ctx: &QueryCtx, height: u64, overruled: &[At]) -> Result<Roster, Error> {
    let due = due(ctx, height)?;
    applied(
        ctx,
        due.into_iter().filter(|(at, _)| !overruled.contains(at)),
    )
}

/// The roster at a height: the stored rows as they stand, or with the changes due by then applied.
pub(crate) enum Listed {
    /// Nothing is due by the height, so each answer reads the rows it names.
    Stored,
    /// Changes are due by the height: the roster with them applied, and the renames among them.
    Applied {
        roster: Roster,
        renamed: Vec<(ProgramId, ProgramId)>,
    },
}

impl Listed {
    pub(crate) fn at(ctx: &QueryCtx, height: u64) -> Result<Listed, Error> {
        let due = due(ctx, height)?;
        if due.is_empty() {
            return Ok(Listed::Stored);
        }
        let renamed = due
            .iter()
            .filter_map(|(at, change)| match change {
                Change::Rename { to, .. } => Some((at.1.clone(), to.clone())),
                _ => None,
            })
            .collect();
        Ok(Listed::Applied {
            roster: applied(ctx, due)?,
            renamed,
        })
    }

    pub(crate) fn programs(&self, ctx: &QueryCtx) -> Result<Vec<Entry>, Error> {
        match self {
            Listed::Stored => Ok(in_id_order(PROGRAMS.all(ctx)?)),
            Listed::Applied { roster, .. } => Ok(roster.programs.values().cloned().collect()),
        }
    }

    pub(crate) fn views(&self, ctx: &QueryCtx) -> Result<Vec<View>, Error> {
        match self {
            Listed::Stored => Ok(in_id_order(VIEWS.all(ctx)?)),
            Listed::Applied { roster, .. } => Ok(roster.views.values().cloned().collect()),
        }
    }

    fn hooks(&self, ctx: &QueryCtx) -> Result<Vec<ProgramId>, Error> {
        match self {
            Listed::Stored => {
                let hooks: BTreeSet<ProgramId> = HOOKS.all(ctx)?.into_iter().collect();
                Ok(hooks.into_iter().collect())
            }
            Listed::Applied { roster, .. } => Ok(roster.hooks.iter().cloned().collect()),
        }
    }

    fn roles(&self, ctx: &QueryCtx) -> Result<Roles, Error> {
        match self {
            Listed::Stored => Ok(table(&ROLES.all(ctx)?.into_iter().collect())),
            Listed::Applied { roster, .. } => Ok(table(&roster.roles)),
        }
    }

    fn program(&self, ctx: &QueryCtx, id: &ProgramId) -> Result<Option<Entry>, Error> {
        match self {
            Listed::Stored => PROGRAMS.get(ctx, id),
            Listed::Applied { roster, .. } => Ok(roster.programs.get(id).cloned()),
        }
    }

    fn lists(&self, ctx: &QueryCtx, id: &ProgramId) -> bool {
        match self {
            Listed::Stored => {
                let runs = PROGRAMS.has(ctx, id);
                runs || VIEWS.has(ctx, id)
            }
            Listed::Applied { roster, .. } => lists(roster, id),
        }
    }

    fn still_holds(&self, ctx: &QueryCtx, (from, to): &(ProgramId, ProgramId)) -> bool {
        let new_id_is_listed = self.lists(ctx, to);
        new_id_is_listed && !self.lists(ctx, from)
    }

    fn hops(&self, ctx: &QueryCtx, height: u64) -> Result<Vec<(ProgramId, ProgramId)>, Error> {
        let landed = RENAMED.scan(ctx, RENAMED.below(&(height + 1)))?;
        let landed = landed.into_iter().map(|((_, from), to)| (from, to));
        Ok(match self {
            Listed::Stored => landed.collect(),
            Listed::Applied { renamed, .. } => landed.chain(renamed.iter().cloned()).collect(),
        })
    }
}

fn in_id_order<V>(rows: Vec<(ProgramId, V)>) -> Vec<V> {
    let by_id: BTreeMap<ProgramId, V> = rows.into_iter().collect();
    by_id.into_values().collect()
}

fn matching_change_waits(
    ctx: &QueryCtx,
    name: &str,
    overruled: &[At],
    this: fn(&Change) -> bool,
) -> Result<bool, Error> {
    Ok(SCHEDULE
        .all(ctx)?
        .into_iter()
        .any(|(at, change)| at.1 == name && !overruled.contains(&at) && this(&change)))
}

fn lists(roster: &Roster, id: &str) -> bool {
    roster.programs.contains_key(id) || roster.views.contains_key(id)
}

fn slug_clash(
    ctx: &QueryCtx,
    id: &str,
    renamed_from: Option<&str>,
    after: &Roster,
) -> Result<Option<ProgramId>, Error> {
    let slug = ::program::slug(id);
    let listed = after.programs.keys().chain(after.views.keys()).cloned();
    let waiting = SCHEDULE.all(ctx)?.into_iter();
    let landing = waiting.filter_map(|(_, change)| change.lands().map(str::to_owned));
    let held = OWNERS.all(ctx)?.into_iter().map(|(name, _)| name);
    let itself = |other: &str| other == id || Some(other) == renamed_from;
    Ok(listed
        .chain(landing)
        .chain(held)
        .find(|other| !itself(other) && ::program::slug(other) == slug))
}

pub(crate) fn renames_at(
    ctx: &QueryCtx,
    height: u64,
) -> Result<Vec<(ProgramId, ProgramId)>, Error> {
    let listed = Listed::at(ctx, height)?;
    let renames = through_later_hops(&listed.hops(ctx, height)?);
    Ok(renames
        .into_iter()
        .filter(|rename| listed.still_holds(ctx, rename))
        .collect())
}

pub(crate) fn program_at(
    ctx: &QueryCtx,
    height: u64,
    asked: ProgramId,
) -> Result<Option<Entry>, Error> {
    let listed = Listed::at(ctx, height)?;
    if let Some(entry) = listed.program(ctx, &asked)? {
        return Ok(Some(entry));
    }
    let renames = through_later_hops(&listed.hops(ctx, height)?);
    let moved = renames
        .into_iter()
        .rev()
        .filter(|(from, _)| *from == asked)
        .find(|rename| listed.still_holds(ctx, rename));
    let runs_as = moved.map_or(asked, |(_, to)| to);
    listed.program(ctx, &runs_as)
}

fn through_later_hops(hops: &[(ProgramId, ProgramId)]) -> Vec<(ProgramId, ProgramId)> {
    let runs_as = |at: usize, to: &ProgramId| {
        let later = hops[at + 1..].iter();
        later.fold(to.clone(), |id, (from, to)| match *from == id {
            true => to.clone(),
            false => id,
        })
    };
    hops.iter()
        .enumerate()
        .map(|(at, (from, to))| (from.clone(), runs_as(at, to)))
        .collect()
}
